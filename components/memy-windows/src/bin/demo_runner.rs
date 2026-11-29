#![cfg_attr(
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
use std::thread;
use std::time::{Duration, Instant};

use memy_pe_loader::{ImportedSymbol, inspect_imports_exports, map_image_with_limit};

const IMAGE_LIMIT: usize = 16 * 1024 * 1024;
const ADDRESS_SPACE_LIMIT: u64 = 256 * 1024 * 1024;
const EXIT_PROCESS_IAT_RVA: usize = 0x2070;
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
const BPF_LD_W_ABS: u16 = 0x20;
const BPF_JMP_JEQ_K: u16 = 0x15;
const BPF_RET_K: u16 = 0x06;
const SECCOMP_RET_KILL_PROCESS: u32 = 0x8000_0000;
const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DemoCase {
    Exit42,
    Fault,
    Timeout,
    CpuLimit,
    ForbiddenWrite,
    UnknownImport,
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
        }
    }

    fn entry_bytes(self) -> &'static [u8] {
        match self {
            Self::Exit42 | Self::UnknownImport => &[
                0xb9, 0x2a, 0x00, 0x00, 0x00, 0xff, 0x25, 0x65, 0x10, 0x00, 0x00,
            ],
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
    fn memy_demo_exit_process() -> !;
}

core::arch::global_asm!(
    ".global memy_demo_exit_process",
    ".type memy_demo_exit_process,@function",
    "memy_demo_exit_process:",
    // Windows x64 passa o primeiro argumento em ECX; Linux exit_group usa EDI.
    "mov edi, ecx",
    "mov eax, 231",
    "syscall",
    "ud2",
);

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
                "uso: memy-pe-demo-runner [--probe exit42|fault|timeout|cpu|blocked-syscall|unknown-import]"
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
        DemoCase::CpuLimit => Duration::from_secs(3),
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
        .stdout(std::process::Stdio::null())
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
    if !is_supported_import_set(&inspection.imports, case) {
        return BAD_IMPORT;
    }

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

    unsafe {
        ptr::copy_nonoverlapping(image.bytes.as_ptr(), mapping.cast::<u8>(), image_size);
        ptr::write_unaligned(
            mapping
                .cast::<u8>()
                .add(EXIT_PROCESS_IAT_RVA)
                .cast::<usize>(),
            memy_demo_exit_process as *const () as usize,
        );
    }
    // O IAT recebeu o endereço de um stub do processo de teste antes de bloquear escrita.
    image.bytes.clear();

    if protect_demo_pages(mapping).is_err() || install_seccomp_filter().is_err() {
        return CHILD_ERROR;
    }

    let entry = unsafe { mapping.cast::<u8>().add(0x1000) };
    let entry: unsafe extern "C" fn() = unsafe { mem::transmute(entry) };
    unsafe { entry() };
    unsafe { memy_demo_exit_process() };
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
            jump_true: 0,
            jump_false: 1,
            value: SYS_EXIT_GROUP,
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

fn is_supported_import_set(imports: &[memy_pe_loader::ImportedModule], case: DemoCase) -> bool {
    if case == DemoCase::UnknownImport || imports.len() != 1 || imports[0].name != "kernel32.dll" {
        return false;
    }
    imports[0].symbols.as_slice()
        == [ImportedSymbol::Name {
            hint: 0,
            name: "ExitProcess".to_owned(),
        }]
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
    data[0x200..0x200 + code.len()].copy_from_slice(code);
    put_u32(&mut data, 0x400, 0x2040); // OriginalFirstThunk.
    put_u32(&mut data, 0x40c, 0x2060); // DLL name RVA.
    put_u32(&mut data, 0x410, 0x2070); // FirstThunk / IAT RVA.
    put_u64(&mut data, 0x440, 0x2080); // Import by name RVA.
    put_u64(&mut data, 0x448, 0);
    put_u64(&mut data, 0x470, 0x2080);
    put_u64(&mut data, 0x478, 0);
    data[0x460..0x46d].copy_from_slice(b"kernel32.dll\0");
    put_u16(&mut data, 0x480, 0); // Hint.
    let imported_name: &[u8] = if case == DemoCase::UnknownImport {
        b"CreateFileA\0"
    } else {
        b"ExitProcess\0"
    };
    data[0x482..0x482 + imported_name.len()].copy_from_slice(imported_name);
    data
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
