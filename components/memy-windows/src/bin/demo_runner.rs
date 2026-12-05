#![cfg_attr(
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright (C) 2026 Memy Linux contributors
    not(all(target_os = "linux", target_arch = "x86_64")),
    allow(dead_code)
)]

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("memy-pe-demo-runner só pode ser compilado em Linux x86-64");

use std::ffi::{c_int, c_ulong, c_void};
use std::mem;
use std::os::unix::process::ExitStatusExt;
use std::process::{self, Child, Command, ExitStatus};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use memy_pe_loader::{ImportedSymbol, inspect_imports_exports, map_image_with_limit};

const IMAGE_LIMIT: usize = 16 * 1024 * 1024;
const ADDRESS_SPACE_LIMIT: u64 = 256 * 1024 * 1024;
const PAGE_SIZE: usize = 0x1000;
const CHILD_ERROR: i32 = 120;
const BAD_IMPORT: i32 = 126;
const PARENT_TIMEOUT: i32 = 124;

const PROT_READ: c_int = 0x1;
const PROT_WRITE: c_int = 0x2;
const PROT_EXEC: c_int = 0x4;
const MAP_PRIVATE: c_int = 0x02;
const MAP_ANONYMOUS: c_int = 0x20;
const RLIMIT_CPU: c_int = 0;
const RLIMIT_CORE: c_int = 4;
const RLIMIT_AS: c_int = 9;
const PR_SET_SECCOMP: c_int = 22;
const PR_SET_NO_NEW_PRIVS: c_int = 38;
const SECCOMP_MODE_FILTER: c_ulong = 2;
const AUDIT_ARCH_X86_64: u32 = 0xc000_003e;
const SYS_EXIT_GROUP: u32 = 231;
const SYS_WRITE: u32 = 1;
const BPF_LD_W_ABS: u16 = 0x20;
const BPF_JMP_JEQ_K: u16 = 0x15;
const BPF_RET_K: u16 = 0x06;
const SECCOMP_RET_KILL_PROCESS: u32 = 0x8000_0000;
const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
const DEMO_MESSAGE: &[u8] = b"Memy Windows console API demo\n";
static IMAGE_START: AtomicUsize = AtomicUsize::new(0);
static IMAGE_END: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DemoCase {
    Exit42,
    Fault,
    Timeout,
    CpuLimit,
    ForbiddenWrite,
    UnknownImport,
    DynamicLoad,
}

impl DemoCase {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "exit42" => Some(Self::Exit42),
            "fault" => Some(Self::Fault),
            "timeout" => Some(Self::Timeout),
            "cpu" => Some(Self::CpuLimit),
            "blocked-syscall" => Some(Self::ForbiddenWrite),
            "unknown-import" => Some(Self::UnknownImport),
            "dynamic-api" => Some(Self::DynamicLoad),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Exit42 => "exit42",
            Self::Fault => "fault",
            Self::Timeout => "timeout",
            Self::CpuLimit => "cpu",
            Self::ForbiddenWrite => "blocked-syscall",
            Self::UnknownImport => "unknown-import",
            Self::DynamicLoad => "dynamic-api",
        }
    }

    fn entry_bytes(self) -> &'static [u8] {
        match self {
            Self::Exit42 | Self::UnknownImport | Self::DynamicLoad => &[],
            Self::Fault => &[0x0f, 0x0b], // ud2: provoca SIGILL no processo auxiliar.
            Self::Timeout | Self::CpuLimit => &[0xeb, 0xfe], // loop curto e determinístico.
            Self::ForbiddenWrite => &[0xb8, 0x01, 0x00, 0x00, 0x00, 0x0f, 0x05],
        }
    }
}

#[repr(C)]
struct RLimit {
    current: u64,
    maximum: u64,
}

#[repr(C)]
struct SockFilter {
    code: u16,
    jump_true: u8,
    jump_false: u8,
    value: u32,
}

#[repr(C)]
struct SockFprog {
    length: u16,
    filter: *const SockFilter,
}

unsafe extern "C" {
    fn mmap(
        address: *mut c_void,
        length: usize,
        protection: c_int,
        flags: c_int,
        file_descriptor: c_int,
        offset: i64,
    ) -> *mut c_void;
    fn mprotect(address: *mut c_void, length: usize, protection: c_int) -> c_int;
    fn setrlimit(resource: c_int, limit: *const RLimit) -> c_int;
    fn prctl(option: c_int, ...) -> c_int;
}

unsafe extern "win64" {
    fn memy_demo_exit_process(code: u32) -> !;
}

core::arch::global_asm!(
    ".global memy_demo_exit_process",
    ".type memy_demo_exit_process,@function",
    "memy_demo_exit_process:",
    "mov edi, ecx",
    "mov eax, 231",
    "syscall",
    "ud2",
);

unsafe extern "win64" fn api_get_std_handle(kind: i32) -> isize {
    if kind == -11 { -11 } else { -1 }
}

unsafe extern "win64" fn api_load_library_a(name: *const u8) -> *mut c_void {
    let Some(name) = image_ascii_str(name, 260) else {
        return ptr::null_mut();
    };
    if name.eq_ignore_ascii_case("kernel32.dll") {
        0x4d45_4d59usize as *mut c_void
    } else {
        ptr::null_mut()
    }
}

unsafe extern "win64" fn api_get_proc_address(
    module: *mut c_void,
    name: *const u8,
) -> *const c_void {
    if module as usize != 0x4d45_4d59 {
        return ptr::null();
    }
    let Some(name) = image_ascii_str(name, 260) else {
        return ptr::null();
    };
    resolve_api("kernel32.dll", name).unwrap_or(0) as *const c_void
}

fn image_ascii_str<'a>(pointer: *const u8, limit: usize) -> Option<&'a str> {
    let start = IMAGE_START.load(Ordering::Relaxed);
    let end = IMAGE_END.load(Ordering::Relaxed);
    let address = pointer as usize;
    if address < start || address >= end {
        return None;
    }
    let available = (end - address).min(limit);
    let bytes = unsafe { std::slice::from_raw_parts(pointer, available) };
    let length = bytes.iter().position(|byte| *byte == 0)?;
    if length == 0 || !bytes[..length].is_ascii() {
        return None;
    }
    std::str::from_utf8(&bytes[..length]).ok()
}

unsafe extern "win64" fn api_write_file(
    handle: isize,
    buffer: *const u8,
    length: u32,
    written: *mut u32,
    overlapped: *mut c_void,
) -> i32 {
    let start = IMAGE_START.load(Ordering::Relaxed);
    let end = IMAGE_END.load(Ordering::Relaxed);
    let address = buffer as usize;
    let Some(last) = address.checked_add(length as usize) else {
        return 0;
    };
    let written_address = written as usize;
    let Some(written_end) = written_address.checked_add(std::mem::size_of::<u32>()) else {
        return 0;
    };
    if !matches!(handle, -11 | 1 | 2)
        || length as usize > 4096
        || address < start
        || last > end
        || written_address < start
        || written_end > end
        || !overlapped.is_null()
    {
        return 0;
    }
    let fd = if handle == 2 { 2 } else { 1 };
    let result: isize;
    unsafe {
        core::arch::asm!("syscall", inlateout("rax") SYS_WRITE as isize => result,
            in("rdi") fd as isize, in("rsi") buffer, in("rdx") length as usize,
            lateout("rcx") _, lateout("r11") _, options(nostack));
        if result < 0 {
            return 0;
        }
        ptr::write_unaligned(written, result as u32);
    }
    1
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match arguments.as_slice() {
        [flag, case] if flag == "--child" => {
            let Some(case) = DemoCase::parse(case) else {
                process::exit(2);
            };
            run_child(case)
        }
        [flag, case] if flag == "--probe" => {
            let Some(case) = DemoCase::parse(case) else {
                eprintln!("caso de demonstração desconhecido");
                process::exit(2);
            };
            run_parent(case)
        }
        [] => run_parent(DemoCase::Exit42),
        _ => {
            eprintln!(
                "uso: memy-pe-demo-runner [--probe exit42|dynamic-api|fault|timeout|cpu|blocked-syscall|unknown-import]"
            );
            process::exit(2);
        }
    };
    process::exit(result);
}

fn run_parent(case: DemoCase) -> i32 {
    let executable = match std::env::current_exe() {
        Ok(path) => path,
        Err(_) => return CHILD_ERROR,
    };
    let mut child = match spawn_child(&executable, case) {
        Ok(child) => child,
        Err(_) => return CHILD_ERROR,
    };
    let timeout = match case {
        DemoCase::Timeout => Duration::from_millis(200),
        DemoCase::CpuLimit => Duration::from_secs(10),
        _ => Duration::from_secs(3),
    };
    match wait_with_timeout(&mut child, timeout) {
        Some(status) => status_code(status),
        None => PARENT_TIMEOUT,
    }
}

fn spawn_child(executable: &std::path::Path, case: DemoCase) -> std::io::Result<Child> {
    Command::new(executable)
        .arg("--child")
        .arg(case.name())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::null())
        .spawn()
}

fn wait_with_timeout(child: &mut Child, timeout: Duration) -> Option<ExitStatus> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Some(ExitStatus::from_raw(1 << 8));
            }
        }
    }
}

fn status_code(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    status.signal().map_or(CHILD_ERROR, |signal| 128 + signal)
}

fn run_child(case: DemoCase) -> i32 {
    if configure_resource_limits().is_err() {
        return CHILD_ERROR;
    }

    let pe = build_fixture(case);
    let mut image = match map_image_with_limit(&pe, IMAGE_LIMIT) {
        Ok(image) => image,
        Err(_) => return CHILD_ERROR,
    };
    let inspection = match inspect_imports_exports(&image) {
        Ok(inspection) => inspection,
        Err(_) => return CHILD_ERROR,
    };
    let Some(functions) = resolve_imports(&inspection.imports, case) else {
        return BAD_IMPORT;
    };

    // Este fixture não usa referências absolutas à base da imagem. O salto ao IAT é RIP-relative.
    let image_size = image.bytes.len();
    let mapping = unsafe {
        mmap(
            ptr::null_mut(),
            image_size,
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    if mapping as isize == -1 {
        return CHILD_ERROR;
    }

    IMAGE_START.store(mapping as usize, Ordering::Relaxed);
    IMAGE_END.store(mapping as usize + image_size, Ordering::Relaxed);
    unsafe {
        ptr::copy_nonoverlapping(image.bytes.as_ptr(), mapping.cast::<u8>(), image_size);
        if !bind_imports(&image, mapping.cast::<u8>(), &functions) {
            return BAD_IMPORT;
        }
    }
    // O IAT recebeu o endereço de um stub do processo de teste antes de bloquear escrita.
    image.bytes.clear();

    if protect_demo_pages(mapping).is_err() || install_seccomp_filter().is_err() {
        return CHILD_ERROR;
    }

    let entry = unsafe { mapping.cast::<u8>().add(0x1000) };
    let entry: unsafe extern "C" fn() = unsafe { mem::transmute(entry) };
    unsafe { entry() };
    unsafe { memy_demo_exit_process(CHILD_ERROR as u32) };
}

fn configure_resource_limits() -> Result<(), ()> {
    set_limit(RLIMIT_CPU, 1, 2)?;
    set_limit(RLIMIT_AS, ADDRESS_SPACE_LIMIT, ADDRESS_SPACE_LIMIT)?;
    set_limit(RLIMIT_CORE, 0, 0)?;
    Ok(())
}

fn set_limit(resource: c_int, current: u64, maximum: u64) -> Result<(), ()> {
    let limit = RLimit { current, maximum };
    let result = unsafe { setrlimit(resource, &limit) };
    if result == 0 { Ok(()) } else { Err(()) }
}

fn protect_demo_pages(mapping: *mut c_void) -> Result<(), ()> {
    let pages = [
        (0, PROT_READ),
        (PAGE_SIZE, PROT_READ | PROT_EXEC),
        (PAGE_SIZE * 2, PROT_READ | PROT_WRITE),
    ];
    for (offset, protection) in pages {
        let address = unsafe { mapping.cast::<u8>().add(offset).cast::<c_void>() };
        if unsafe { mprotect(address, PAGE_SIZE, protection) } != 0 {
            return Err(());
        }
    }
    Ok(())
}

fn install_seccomp_filter() -> Result<(), ()> {
    let filter = [
        SockFilter {
            code: BPF_LD_W_ABS,
            jump_true: 0,
            jump_false: 0,
            value: 4,
        },
        SockFilter {
            code: BPF_JMP_JEQ_K,
            jump_true: 1,
            jump_false: 0,
            value: AUDIT_ARCH_X86_64,
        },
        SockFilter {
            code: BPF_RET_K,
            jump_true: 0,
            jump_false: 0,
            value: SECCOMP_RET_KILL_PROCESS,
        },
        SockFilter {
            code: BPF_LD_W_ABS,
            jump_true: 0,
            jump_false: 0,
            value: 0,
        },
        SockFilter {
            code: BPF_JMP_JEQ_K,
            jump_true: 4,
            jump_false: 0,
            value: SYS_EXIT_GROUP,
        },
        SockFilter {
            code: BPF_JMP_JEQ_K,
            jump_true: 0,
            jump_false: 4,
            value: SYS_WRITE,
        },
        SockFilter {
            code: BPF_LD_W_ABS,
            jump_true: 0,
            jump_false: 0,
            value: 16,
        },
        SockFilter {
            code: BPF_JMP_JEQ_K,
            jump_true: 1,
            jump_false: 0,
            value: 1,
        },
        SockFilter {
            code: BPF_JMP_JEQ_K,
            jump_true: 0,
            jump_false: 1,
            value: 2,
        },
        SockFilter {
            code: BPF_RET_K,
            jump_true: 0,
            jump_false: 0,
            value: SECCOMP_RET_ALLOW,
        },
        SockFilter {
            code: BPF_RET_K,
            jump_true: 0,
            jump_false: 0,
            value: SECCOMP_RET_KILL_PROCESS,
        },
    ];
    let program = SockFprog {
        length: filter.len() as u16,
        filter: filter.as_ptr(),
    };
    let no_new_privs = unsafe {
        prctl(
            PR_SET_NO_NEW_PRIVS,
            1 as c_ulong,
            0 as c_ulong,
            0 as c_ulong,
            0 as c_ulong,
        )
    };
    if no_new_privs != 0 {
        return Err(());
    }
    let seccomp = unsafe {
        prctl(
            PR_SET_SECCOMP,
            SECCOMP_MODE_FILTER,
            &program as *const SockFprog as c_ulong,
            0 as c_ulong,
            0 as c_ulong,
        )
    };
    if seccomp == 0 { Ok(()) } else { Err(()) }
}

fn resolve_imports(
    imports: &[memy_pe_loader::ImportedModule],
    case: DemoCase,
) -> Option<Vec<usize>> {
    if case == DemoCase::UnknownImport {
        return None;
    }
    let mut result = Vec::new();
    for module in imports {
        if !module.name.eq_ignore_ascii_case("kernel32.dll") {
            return None;
        }
        for symbol in &module.symbols {
            let ImportedSymbol::Name { name, .. } = symbol else {
                return None;
            };
            let address = resolve_api(&module.name, name)?;
            result.push(address);
        }
    }
    (result.len() == 3).then_some(result)
}

fn resolve_api(dll: &str, name: &str) -> Option<usize> {
    if !dll.eq_ignore_ascii_case("kernel32.dll") {
        return None;
    }
    if name.eq_ignore_ascii_case("GetStdHandle") {
        return Some(api_get_std_handle as *const () as usize);
    }
    if name.eq_ignore_ascii_case("LoadLibraryA") {
        return Some(api_load_library_a as *const () as usize);
    }
    if name.eq_ignore_ascii_case("GetProcAddress") {
        return Some(api_get_proc_address as *const () as usize);
    }
    if name.eq_ignore_ascii_case("WriteFile") {
        return Some(api_write_file as *const () as usize);
    }
    if name.eq_ignore_ascii_case("ExitProcess") {
        return Some(memy_demo_exit_process as *const () as usize);
    }
    None
}

fn bind_imports(
    image: &memy_pe_loader::MappedImage,
    mapping: *mut u8,
    functions: &[usize],
) -> bool {
    let Some(directory) = image.headers.data_directories.get(1) else {
        return functions.is_empty();
    };
    if directory.virtual_address == 0 {
        return functions.is_empty();
    }
    let mut descriptor = directory.virtual_address as usize;
    let mut function_index = 0;
    loop {
        let Some(bytes) = image.bytes.get(descriptor..descriptor + 20) else {
            return false;
        };
        let original_thunk = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let first_thunk = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
        if original_thunk == 0 && first_thunk == 0 {
            break;
        }
        let mut index = 0usize;
        loop {
            let thunk_at = original_thunk + index * 8;
            let Some(thunk_bytes) = image.bytes.get(thunk_at..thunk_at + 8) else {
                return false;
            };
            let thunk = u64::from_le_bytes(thunk_bytes.try_into().unwrap());
            if thunk == 0 {
                break;
            }
            let Some(function) = functions.get(function_index) else {
                return false;
            };
            unsafe {
                ptr::write_unaligned(
                    mapping.add(first_thunk + index * 8).cast::<usize>(),
                    *function,
                );
            }
            function_index += 1;
            index += 1;
        }
        descriptor += 20;
    }
    function_index == functions.len()
}

fn build_fixture(case: DemoCase) -> Vec<u8> {
    let mut data = vec![0u8; 0x600];
    data[0..2].copy_from_slice(b"MZ");
    put_u32(&mut data, 0x3c, 0x80);
    data[0x80..0x84].copy_from_slice(b"PE\0\0");
    let coff = 0x84;
    let optional = 0x98;
    let sections = optional + 240;
    put_u16(&mut data, coff, 0x8664);
    put_u16(&mut data, coff + 2, 2);
    put_u16(&mut data, coff + 16, 240);
    put_u16(&mut data, coff + 18, 0x0022);
    put_u16(&mut data, optional, 0x020b);
    put_u32(&mut data, optional + 16, 0x1000);
    put_u64(&mut data, optional + 24, 0x0000_0001_4000_0000);
    put_u32(&mut data, optional + 32, 0x1000);
    put_u32(&mut data, optional + 36, 0x200);
    put_u32(&mut data, optional + 56, 0x3000);
    put_u32(&mut data, optional + 60, 0x200);
    put_u16(&mut data, optional + 68, 3); // IMAGE_SUBSYSTEM_WINDOWS_CUI.
    put_u32(&mut data, optional + 108, 16);
    put_u32(&mut data, optional + 120, 0x2000); // IMAGE_DIRECTORY_ENTRY_IMPORT.
    put_u32(&mut data, optional + 124, 40);

    data[sections..sections + 5].copy_from_slice(b".text");
    put_u32(&mut data, sections + 8, 0x100);
    put_u32(&mut data, sections + 12, 0x1000);
    put_u32(&mut data, sections + 16, 0x200);
    put_u32(&mut data, sections + 20, 0x200);
    put_u32(&mut data, sections + 36, 0x6000_0020);
    let idata = sections + 40;
    data[idata..idata + 6].copy_from_slice(b".idata");
    put_u32(&mut data, idata + 8, 0x100);
    put_u32(&mut data, idata + 12, 0x2000);
    put_u32(&mut data, idata + 16, 0x200);
    put_u32(&mut data, idata + 20, 0x400);
    put_u32(&mut data, idata + 36, 0xc000_0040);

    let code = case.entry_bytes();
    if case == DemoCase::DynamicLoad {
        let program = build_dynamic_program();
        data[0x200..0x200 + program.len()].copy_from_slice(&program);
    } else if code.is_empty() {
        let mut program = vec![0xb9, 0xf5, 0xff, 0xff, 0xff]; // GetStdHandle(STD_OUTPUT_HANDLE)
        append_iat_call(&mut program, 0x1000, 0x2070);
        program.extend_from_slice(&[0x48, 0x89, 0xc1]); // rcx = handle
        program.extend_from_slice(&[0x48, 0x8d, 0x15]);
        let message_next = 0x1000 + program.len() as u32 + 4;
        program.extend_from_slice(&(0x2100i32 - message_next as i32).to_le_bytes());
        program.extend_from_slice(&[0x41, 0xb8]);
        program.extend_from_slice(&(DEMO_MESSAGE.len() as u32).to_le_bytes());
        program.extend_from_slice(&[0x4c, 0x8d, 0x0d]); // r9 = &written
        let written_next = 0x1000 + program.len() as u32 + 4;
        program.extend_from_slice(&(0x2180i32 - written_next as i32).to_le_bytes());
        program.extend_from_slice(&[0x48, 0x83, 0xec, 0x28]); // Win64 shadow space + arg 5
        program.extend_from_slice(&[0x48, 0xc7, 0x44, 0x24, 0x20, 0, 0, 0, 0]);
        append_iat_call(&mut program, 0x1000, 0x2078);
        program.extend_from_slice(&[0x48, 0x83, 0xc4, 0x28]);
        program.extend_from_slice(&[0xb9, 0x2a, 0, 0, 0]);
        append_iat_call(&mut program, 0x1000, 0x2080);
        program.push(0x0f);
        program.push(0x0b);
        data[0x200..0x200 + program.len()].copy_from_slice(&program);
    } else {
        data[0x200..0x200 + code.len()].copy_from_slice(code);
    }
    put_u32(&mut data, 0x400, 0x2040); // OriginalFirstThunk.
    put_u32(&mut data, 0x40c, 0x2060); // DLL name RVA.
    put_u32(&mut data, 0x410, 0x2070); // FirstThunk / IAT RVA.
    let thunk_names = [0x2090, 0x20b0, 0x20d0];
    put_u64(&mut data, 0x440, thunk_names[0]);
    put_u64(&mut data, 0x448, thunk_names[1]);
    put_u64(&mut data, 0x450, thunk_names[2]);
    put_u64(&mut data, 0x458, 0);
    put_u64(&mut data, 0x470, thunk_names[0]);
    put_u64(&mut data, 0x478, thunk_names[1]);
    put_u64(&mut data, 0x480, thunk_names[2]);
    put_u64(&mut data, 0x488, 0);
    data[0x460..0x46d].copy_from_slice(b"kernel32.dll\0");
    put_u16(&mut data, 0x490, 0);
    let names: [&[u8]; 3] = if case == DemoCase::UnknownImport {
        [b"CreateFileA\0", b"WriteFile\0", b"ExitProcess\0"]
    } else if case == DemoCase::DynamicLoad {
        [b"GetProcAddress\0", b"ExitProcess\0", b"LoadLibraryA\0"]
    } else {
        [b"GetStdHandle\0", b"WriteFile\0", b"ExitProcess\0"]
    };
    for (rva, name) in [(0x492usize, names[0]), (0x4b2, names[1]), (0x4d2, names[2])] {
        data[rva..rva + name.len()].copy_from_slice(name);
    }
    data[0x540..0x540 + b"GetStdHandle\0".len()].copy_from_slice(b"GetStdHandle\0");
    data[0x560..0x560 + b"WriteFile\0".len()].copy_from_slice(b"WriteFile\0");
    data[0x56e..0x56e + b"ExitProcess\0".len()].copy_from_slice(b"ExitProcess\0");
    data[0x500..0x500 + DEMO_MESSAGE.len()].copy_from_slice(DEMO_MESSAGE);
    data
}

fn build_dynamic_program() -> Vec<u8> {
    let mut code = vec![0x48, 0x83, 0xec, 0x28]; // Win64 shadow space and stack argument.
    append_lea_rip(&mut code, &[0x48, 0x8d, 0x0d], 0x1000, 0x2060); // rcx = DLL name.
    append_iat_call(&mut code, 0x1000, 0x2080); // LoadLibraryA.
    code.extend_from_slice(&[0x49, 0x89, 0xc4]); // r12 = HMODULE.

    code.extend_from_slice(&[0x4c, 0x89, 0xe1]); // rcx = HMODULE.
    append_lea_rip(&mut code, &[0x48, 0x8d, 0x15], 0x1000, 0x2140);
    append_iat_call(&mut code, 0x1000, 0x2070); // GetProcAddress("GetStdHandle").
    code.extend_from_slice(&[0x48, 0x89, 0xc3]); // rbx = function pointer.
    code.extend_from_slice(&[0xb9, 0xf5, 0xff, 0xff, 0xff]);
    code.extend_from_slice(&[0xff, 0xd3]); // call GetStdHandle.
    code.extend_from_slice(&[0x49, 0x89, 0xc5]); // r13 = stdout handle.

    code.extend_from_slice(&[0x4c, 0x89, 0xe1]); // rcx = HMODULE.
    append_lea_rip(&mut code, &[0x48, 0x8d, 0x15], 0x1000, 0x2160);
    append_iat_call(&mut code, 0x1000, 0x2070); // GetProcAddress("WriteFile").
    code.extend_from_slice(&[0x48, 0x89, 0xc3]); // rbx = function pointer.
    code.extend_from_slice(&[0x4c, 0x89, 0xe9]); // rcx = stdout handle.
    append_lea_rip(&mut code, &[0x48, 0x8d, 0x15], 0x1000, 0x2100);
    code.extend_from_slice(&[0x41, 0xb8]);
    code.extend_from_slice(&(DEMO_MESSAGE.len() as u32).to_le_bytes());
    append_lea_rip(&mut code, &[0x4c, 0x8d, 0x0d], 0x1000, 0x2180);
    code.extend_from_slice(&[0x48, 0xc7, 0x44, 0x24, 0x20, 0, 0, 0, 0]);
    code.extend_from_slice(&[0xff, 0xd3]); // call WriteFile.

    code.extend_from_slice(&[0x4c, 0x89, 0xe1]); // rcx = HMODULE.
    append_lea_rip(&mut code, &[0x48, 0x8d, 0x15], 0x1000, 0x216e);
    append_iat_call(&mut code, 0x1000, 0x2070); // GetProcAddress("ExitProcess").
    code.extend_from_slice(&[0xb9, 0x2a, 0, 0, 0]);
    code.extend_from_slice(&[0xff, 0xd0]); // call ExitProcess(42).
    code.extend_from_slice(&[0x0f, 0x0b]);
    code
}

fn append_lea_rip(code: &mut Vec<u8>, opcode: &[u8], base_rva: u32, target_rva: u32) {
    code.extend_from_slice(opcode);
    let next = base_rva + code.len() as u32 + 4;
    code.extend_from_slice(&(target_rva as i32 - next as i32).to_le_bytes());
}

fn append_iat_call(code: &mut Vec<u8>, base_rva: u32, target_rva: u32) {
    code.extend_from_slice(&[0xff, 0x15]);
    let next = base_rva + code.len() as u32 + 4;
    code.extend_from_slice(&(target_rva as i32 - next as i32).to_le_bytes());
}

fn put_u16(data: &mut [u8], offset: usize, value: u16) {
    data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u64(data: &mut [u8], offset: usize, value: u64) {
    data[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::resolve_api;

    #[test]
    fn api_registry_ignores_ascii_case() {
        assert!(resolve_api("KERNEL32.DLL", "getstdhandle").is_some());
        assert!(resolve_api("Kernel32.dll", "WRITEFILE").is_some());
        assert!(resolve_api("kernel32.DLL", "ExitProcess").is_some());
    }

    #[test]
    fn api_registry_rejects_unknown_module_or_symbol() {
        assert!(resolve_api("user32.dll", "ExitProcess").is_none());
        assert!(resolve_api("kernel32.dll", "CreateFileA").is_none());
    }
}
