// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright (C) 2026 Memy Linux contributors
use std::env;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::process;

use memy_pe_loader::{
    ExportTarget, ImportedSymbol, MAX_MAPPED_IMAGE_SIZE, SectionHeader, inspect_imports_exports,
    map_image_with_limit,
};

const MAX_INPUT_SIZE: usize = 256 * 1024 * 1024;
const MAX_DISPLAYED_SYMBOLS: usize = 200;
const MAX_DISPLAYED_MODULES: usize = 200;
const READ_CHUNK_SIZE: usize = 64 * 1024;

fn main() {
    let mut args = env::args_os();
    let program = args.next().unwrap_or_default();
    let Some(path) = args.next() else {
        eprintln!("uso: {} <arquivo PE x86-64>", Path::new(&program).display());
        process::exit(2);
    };
    if args.next().is_some() {
        eprintln!("informe apenas um arquivo PE");
        process::exit(2);
    }

    if let Err(error) = inspect_file(Path::new(&path)) {
        eprintln!("erro: {error}");
        process::exit(1);
    }
}

fn inspect_file(path: &Path) -> Result<(), String> {
    let bytes = read_bounded_file(path)?;
    let image = map_image_with_limit(&bytes, MAX_MAPPED_IMAGE_SIZE)
        .map_err(|error| format!("cabeçalho ou seções PE inválidos: {error}"))?;
    let symbols = inspect_imports_exports(&image)
        .map_err(|error| format!("diretórios de imports/exports inválidos: {error}"))?;

    println!("Arquivo: {}", path.display());
    println!("Formato: PE32+ x86-64");
    println!("Base preferida: 0x{:016x}", image.headers.image_base);
    println!(
        "Ponto de entrada (RVA): 0x{:08x}",
        image.headers.entry_point_rva
    );
    println!("Tamanho da imagem: {} bytes", image.headers.size_of_image);
    println!("Seções: {}", image.headers.sections.len());
    for section in &image.headers.sections {
        let name = section_name(section);
        println!(
            "  {name:<8} RVA 0x{:08x}  arquivo {} bytes  flags 0x{:08x}",
            section.virtual_address, section.raw_size, section.characteristics
        );
    }
    if let Some(hint) = detect_upx(&bytes, &image.headers.sections) {
        println!(
            "Aviso: {hint}. Os imports listados podem estar incompletos se o programa descompactar código em tempo de execução."
        );
    }

    println!("Módulos importados: {}", symbols.imports.len());
    if let Some(name) = &symbols.exported_module_name {
        println!("Módulo exportador: {name}");
    }
    let mut shown = 0usize;
    for module in symbols.imports.iter().take(MAX_DISPLAYED_MODULES) {
        println!("  {}", module.name);
        for symbol in &module.symbols {
            if shown >= MAX_DISPLAYED_SYMBOLS {
                break;
            }
            match symbol {
                ImportedSymbol::Name { name, hint } => println!("    {name} (hint {hint})"),
                ImportedSymbol::Ordinal(ordinal) => println!("    ordinal #{ordinal}"),
            }
            shown += 1;
        }
        if shown >= MAX_DISPLAYED_SYMBOLS {
            break;
        }
    }
    let total_imports: usize = symbols
        .imports
        .iter()
        .map(|module| module.symbols.len())
        .sum();
    if total_imports > shown {
        println!("  ... mais {} imports não exibidos", total_imports - shown);
    }
    if symbols.imports.len() > MAX_DISPLAYED_MODULES {
        println!(
            "  ... mais {} módulos não exibidos",
            symbols.imports.len() - MAX_DISPLAYED_MODULES
        );
    }

    println!("Exports: {}", symbols.exports.len());
    for export in symbols.exports.iter().take(MAX_DISPLAYED_SYMBOLS) {
        let name = export.name.as_deref().unwrap_or("<sem nome>");
        match &export.target {
            ExportTarget::Rva(rva) => {
                println!("  #{:<6} {name} RVA 0x{rva:08x}", export.ordinal)
            }
            ExportTarget::Forwarder(target) => {
                println!("  #{:<6} {name} -> {target}", export.ordinal)
            }
        }
    }
    if symbols.exports.len() > MAX_DISPLAYED_SYMBOLS {
        println!(
            "  ... mais {} exports não exibidos",
            symbols.exports.len() - MAX_DISPLAYED_SYMBOLS
        );
    }

    println!("\nInspeção estática: nenhum código do arquivo foi executado.");
    Ok(())
}

fn section_name(section: &SectionHeader) -> String {
    let end = section
        .name
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(section.name.len());
    String::from_utf8_lossy(&section.name[..end]).into_owned()
}

fn detect_upx(bytes: &[u8], sections: &[SectionHeader]) -> Option<&'static str> {
    let has_upx0 = sections
        .iter()
        .any(|section| section_name(section) == "UPX0");
    let has_upx1 = sections
        .iter()
        .any(|section| section_name(section) == "UPX1");
    let has_upx2 = sections
        .iter()
        .any(|section| section_name(section) == "UPX2");
    let upx0_is_virtual_only = sections.iter().any(|section| {
        section_name(section) == "UPX0" && section.raw_size == 0 && section.virtual_size > 0
    });
    let has_upx_marker = bytes.windows(4).any(|window| window == b"UPX!");

    let has_upx_section = has_upx0 || has_upx1 || has_upx2;
    let section_pair_matches_layout = has_upx0 && has_upx1 && upx0_is_virtual_only;
    let marker_matches_section = has_upx_marker && has_upx_section;

    if section_pair_matches_layout || marker_matches_section {
        Some("há sinais compatíveis com compactação UPX")
    } else if has_upx_section || has_upx_marker {
        Some("há um sinal isolado associado ao UPX; a identificação é inconclusiva")
    } else {
        None
    }
}

fn read_bounded_file(path: &Path) -> Result<Vec<u8>, String> {
    let mut file =
        File::open(path).map_err(|error| format!("não foi possível abrir o arquivo: {error}"))?;
    let file_size = file
        .metadata()
        .map_err(|error| format!("não foi possível ler os metadados: {error}"))?
        .len();
    if file_size > MAX_INPUT_SIZE as u64 {
        return Err(format!(
            "arquivo excede o limite de {} MiB",
            MAX_INPUT_SIZE / (1024 * 1024)
        ));
    }

    let capacity = usize::try_from(file_size)
        .map_err(|_| "tamanho do arquivo não cabe neste sistema".to_owned())?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(capacity)
        .map_err(|_| "memória insuficiente para ler o arquivo".to_owned())?;

    let mut chunk = [0u8; READ_CHUNK_SIZE];
    loop {
        let count = file
            .read(&mut chunk)
            .map_err(|error| format!("falha ao ler o arquivo: {error}"))?;
        if count == 0 {
            break;
        }
        if count > MAX_INPUT_SIZE.saturating_sub(bytes.len()) {
            return Err(format!(
                "arquivo excede o limite de {} MiB",
                MAX_INPUT_SIZE / (1024 * 1024)
            ));
        }
        bytes
            .try_reserve(count)
            .map_err(|_| "memória insuficiente para ler o arquivo".to_owned())?;
        bytes.extend_from_slice(&chunk[..count]);
    }
    Ok(bytes)
}
