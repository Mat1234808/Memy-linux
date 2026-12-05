// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright (C) 2026 Memy Linux contributors
//! Inspeção limitada das tabelas de imports e exports de uma imagem PE mapeada.

use std::fmt;

use crate::MappedImage;

const EXPORT_DIRECTORY_INDEX: usize = 0;
const IMPORT_DIRECTORY_INDEX: usize = 1;
const EXPORT_DIRECTORY_SIZE: usize = 40;
const IMPORT_DESCRIPTOR_SIZE: usize = 20;
const MAX_INSPECTED_ENTRIES: usize = 100_000;
const MAX_STRING_LENGTH: usize = 4096;
const ORDINAL_FLAG64: u64 = 1 << 63;
const ORDINAL_RESERVED_MASK64: u64 = 0x7fff_ffff_ffff_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectionError {
    InvalidDirectory(&'static str),
    DirectoryOutOfBounds(&'static str),
    Truncated(&'static str),
    InvalidValue(&'static str),
    InvalidRva(u32),
    UnterminatedString(u32),
    InvalidString(u32),
    MissingTerminator(&'static str),
    InvalidOrdinalIndex(u16),
    TooManyEntries,
    AllocationFailed,
}

impl fmt::Display for InspectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDirectory(name) => write!(f, "diretório PE inválido: {name}"),
            Self::DirectoryOutOfBounds(name) => {
                write!(f, "diretório PE fora da imagem: {name}")
            }
            Self::Truncated(table) => write!(f, "tabela PE truncada: {table}"),
            Self::InvalidValue(field) => write!(f, "valor inválido em {field}"),
            Self::InvalidRva(rva) => write!(f, "RVA fora da imagem: 0x{rva:x}"),
            Self::UnterminatedString(rva) => {
                write!(f, "string sem terminador dentro do limite em RVA 0x{rva:x}")
            }
            Self::InvalidString(rva) => write!(f, "string ASCII inválida em RVA 0x{rva:x}"),
            Self::MissingTerminator(table) => {
                write!(f, "terminador ausente na tabela PE: {table}")
            }
            Self::InvalidOrdinalIndex(index) => {
                write!(f, "índice ordinal de exportação inválido: {index}")
            }
            Self::TooManyEntries => write!(f, "tabelas PE excedem o limite de entradas"),
            Self::AllocationFailed => write!(f, "memória insuficiente para inspecionar tabelas PE"),
        }
    }
}

impl std::error::Error for InspectionError {}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportExportInfo {
    pub imports: Vec<ImportedModule>,
    pub exported_module_name: Option<String>,
    pub exports: Vec<ExportedSymbol>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedModule {
    pub name: String,
    pub symbols: Vec<ImportedSymbol>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportedSymbol {
    Name { hint: u16, name: String },
    Ordinal(u16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedSymbol {
    pub ordinal: u32,
    pub name: Option<String>,
    pub target: ExportTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportTarget {
    Rva(u32),
    Forwarder(String),
}

/// Lists imports and exports without loading modules or resolving symbols.
pub fn inspect_imports_exports(image: &MappedImage) -> Result<ImportExportInfo, InspectionError> {
    let imports = inspect_imports(image)?;
    let (exported_module_name, exports) = inspect_exports(image)?;
    Ok(ImportExportInfo {
        imports,
        exported_module_name,
        exports,
    })
}

fn get_directory(
    image: &MappedImage,
    index: usize,
    name: &'static str,
) -> Result<Option<(usize, usize)>, InspectionError> {
    let Some(directory) = image.headers.data_directories.get(index) else {
        return Ok(None);
    };
    match (directory.virtual_address, directory.size) {
        (0, 0) => Ok(None),
        (0, _) | (_, 0) => Err(InspectionError::InvalidDirectory(name)),
        (rva, size) => {
            let start =
                usize::try_from(rva).map_err(|_| InspectionError::DirectoryOutOfBounds(name))?;
            let size =
                usize::try_from(size).map_err(|_| InspectionError::DirectoryOutOfBounds(name))?;
            let end = start
                .checked_add(size)
                .ok_or(InspectionError::DirectoryOutOfBounds(name))?;
            if image.bytes.get(start..end).is_none() {
                return Err(InspectionError::DirectoryOutOfBounds(name));
            }
            Ok(Some((start, end)))
        }
    }
}

fn checked_range(
    image: &MappedImage,
    rva: u32,
    size: usize,
) -> Result<std::ops::Range<usize>, InspectionError> {
    let start = usize::try_from(rva).map_err(|_| InspectionError::InvalidRva(rva))?;
    let end = start
        .checked_add(size)
        .ok_or(InspectionError::InvalidRva(rva))?;
    if image.bytes.get(start..end).is_none() {
        return Err(InspectionError::InvalidRva(rva));
    }
    Ok(start..end)
}

fn read_u16(image: &MappedImage, rva: u32) -> Result<u16, InspectionError> {
    let range = checked_range(image, rva, 2)?;
    Ok(u16::from_le_bytes([
        image.bytes[range.start],
        image.bytes[range.start + 1],
    ]))
}

fn read_u32(image: &MappedImage, rva: u32) -> Result<u32, InspectionError> {
    let range = checked_range(image, rva, 4)?;
    Ok(u32::from_le_bytes([
        image.bytes[range.start],
        image.bytes[range.start + 1],
        image.bytes[range.start + 2],
        image.bytes[range.start + 3],
    ]))
}

fn read_u64(image: &MappedImage, rva: u32) -> Result<u64, InspectionError> {
    let range = checked_range(image, rva, 8)?;
    Ok(u64::from_le_bytes([
        image.bytes[range.start],
        image.bytes[range.start + 1],
        image.bytes[range.start + 2],
        image.bytes[range.start + 3],
        image.bytes[range.start + 4],
        image.bytes[range.start + 5],
        image.bytes[range.start + 6],
        image.bytes[range.start + 7],
    ]))
}

fn read_ascii_z(
    image: &MappedImage,
    rva: u32,
    upper_bound: usize,
) -> Result<String, InspectionError> {
    let start = usize::try_from(rva).map_err(|_| InspectionError::InvalidRva(rva))?;
    let bound = upper_bound.min(image.bytes.len());
    if start >= bound {
        return Err(InspectionError::InvalidRva(rva));
    }
    let scan_end = start.saturating_add(MAX_STRING_LENGTH).min(bound);
    let bytes = &image.bytes[start..scan_end];
    let nul = bytes
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(InspectionError::UnterminatedString(rva))?;
    if nul == 0 || !bytes[..nul].is_ascii() {
        return Err(InspectionError::InvalidString(rva));
    }
    let mut result = String::new();
    result
        .try_reserve(nul)
        .map_err(|_| InspectionError::AllocationFailed)?;
    result.push_str(
        std::str::from_utf8(&bytes[..nul]).map_err(|_| InspectionError::InvalidString(rva))?,
    );
    Ok(result)
}

fn is_zero_import_descriptor(image: &MappedImage, at: usize) -> bool {
    image.bytes[at..at + IMPORT_DESCRIPTOR_SIZE]
        .iter()
        .all(|byte| *byte == 0)
}

fn inspect_imports(image: &MappedImage) -> Result<Vec<ImportedModule>, InspectionError> {
    let Some((mut cursor, end)) = get_directory(image, IMPORT_DIRECTORY_INDEX, "imports")? else {
        return Ok(Vec::new());
    };
    let mut modules = Vec::new();
    let mut total_symbols = 0usize;
    let mut terminated = false;
    while cursor
        .checked_add(IMPORT_DESCRIPTOR_SIZE)
        .is_some_and(|next| next <= end)
    {
        if is_zero_import_descriptor(image, cursor) {
            terminated = true;
            break;
        }
        if modules.len() >= MAX_INSPECTED_ENTRIES {
            return Err(InspectionError::TooManyEntries);
        }
        let oft = read_u32(image, cursor as u32)?;
        let name_rva = read_u32(image, (cursor + 12) as u32)?;
        let first_thunk = read_u32(image, (cursor + 16) as u32)?;
        if name_rva == 0 || first_thunk == 0 {
            return Err(InspectionError::InvalidValue("IMAGE_IMPORT_DESCRIPTOR"));
        }
        let module_name = read_ascii_z(image, name_rva, image.bytes.len())?;
        let lookup_rva = if oft == 0 { first_thunk } else { oft };
        let symbols = inspect_thunks(image, lookup_rva, &mut total_symbols)?;
        modules
            .try_reserve(1)
            .map_err(|_| InspectionError::AllocationFailed)?;
        modules.push(ImportedModule {
            name: module_name,
            symbols,
        });
        cursor += IMPORT_DESCRIPTOR_SIZE;
    }
    if !terminated {
        return Err(InspectionError::MissingTerminator("import descriptors"));
    }
    Ok(modules)
}

fn inspect_thunks(
    image: &MappedImage,
    table_rva: u32,
    total_symbols: &mut usize,
) -> Result<Vec<ImportedSymbol>, InspectionError> {
    let mut symbols = Vec::new();
    for index in 0..MAX_INSPECTED_ENTRIES {
        let byte_offset = index
            .checked_mul(8)
            .ok_or(InspectionError::TooManyEntries)?;
        let offset = u32::try_from(byte_offset).map_err(|_| InspectionError::TooManyEntries)?;
        let slot_rva = table_rva
            .checked_add(offset)
            .ok_or(InspectionError::InvalidRva(table_rva))?;
        let thunk = read_u64(image, slot_rva)?;
        if thunk == 0 {
            return Ok(symbols);
        }
        *total_symbols += 1;
        if *total_symbols > MAX_INSPECTED_ENTRIES {
            return Err(InspectionError::TooManyEntries);
        }
        let symbol = if thunk & ORDINAL_FLAG64 != 0 {
            if thunk & ORDINAL_RESERVED_MASK64 != 0 {
                return Err(InspectionError::InvalidValue("ordinal import thunk"));
            }
            ImportedSymbol::Ordinal(thunk as u16)
        } else {
            let name_rva = u32::try_from(thunk)
                .map_err(|_| InspectionError::InvalidValue("import name RVA"))?;
            let hint = read_u16(image, name_rva)?;
            let string_rva = name_rva
                .checked_add(2)
                .ok_or(InspectionError::InvalidRva(name_rva))?;
            ImportedSymbol::Name {
                hint,
                name: read_ascii_z(image, string_rva, image.bytes.len())?,
            }
        };
        symbols
            .try_reserve(1)
            .map_err(|_| InspectionError::AllocationFailed)?;
        symbols.push(symbol);
    }
    Err(InspectionError::TooManyEntries)
}

fn inspect_exports(
    image: &MappedImage,
) -> Result<(Option<String>, Vec<ExportedSymbol>), InspectionError> {
    let Some((directory_start, directory_end)) =
        get_directory(image, EXPORT_DIRECTORY_INDEX, "exports")?
    else {
        return Ok((None, Vec::new()));
    };
    if directory_end - directory_start < EXPORT_DIRECTORY_SIZE {
        return Err(InspectionError::Truncated("export directory"));
    }
    let directory_rva =
        u32::try_from(directory_start).map_err(|_| InspectionError::InvalidRva(0))?;
    let module_name_rva = read_u32(image, directory_rva + 12)?;
    let ordinal_base = read_u32(image, directory_rva + 16)?;
    let function_count = usize::try_from(read_u32(image, directory_rva + 20)?)
        .map_err(|_| InspectionError::TooManyEntries)?;
    let name_count = usize::try_from(read_u32(image, directory_rva + 24)?)
        .map_err(|_| InspectionError::TooManyEntries)?;
    if function_count > MAX_INSPECTED_ENTRIES || name_count > MAX_INSPECTED_ENTRIES {
        return Err(InspectionError::TooManyEntries);
    }
    let functions_rva = read_u32(image, directory_rva + 28)?;
    let names_rva = read_u32(image, directory_rva + 32)?;
    let ordinals_rva = read_u32(image, directory_rva + 36)?;
    let module_name = if module_name_rva == 0 {
        None
    } else {
        Some(read_ascii_z(image, module_name_rva, image.bytes.len())?)
    };

    let function_table = checked_table(
        image,
        functions_rva,
        function_count,
        4,
        "export address table",
    )?;
    let names_table = checked_table(image, names_rva, name_count, 4, "export name pointer table")?;
    let ordinals_table = checked_table(image, ordinals_rva, name_count, 2, "export ordinal table")?;
    let mut names_by_function: Vec<Vec<String>> = Vec::new();
    names_by_function
        .try_reserve_exact(function_count)
        .map_err(|_| InspectionError::AllocationFailed)?;
    names_by_function.resize_with(function_count, Vec::new);

    for index in 0..name_count {
        let name_rva = read_u32(image, (names_table.start + index * 4) as u32)?;
        let ordinal_index = read_u16(image, (ordinals_table.start + index * 2) as u32)?;
        let ordinal_index_usize = usize::from(ordinal_index);
        if ordinal_index_usize >= function_count {
            return Err(InspectionError::InvalidOrdinalIndex(ordinal_index));
        }
        if read_u32(
            image,
            (function_table.start + ordinal_index_usize * 4) as u32,
        )? == 0
        {
            return Err(InspectionError::InvalidOrdinalIndex(ordinal_index));
        }
        let name = read_ascii_z(image, name_rva, image.bytes.len())?;
        names_by_function[ordinal_index_usize]
            .try_reserve(1)
            .map_err(|_| InspectionError::AllocationFailed)?;
        names_by_function[ordinal_index_usize].push(name);
    }

    let mut exports = Vec::new();
    for (index, names) in names_by_function.into_iter().enumerate() {
        let function_rva = read_u32(image, (function_table.start + index * 4) as u32)?;
        if function_rva == 0 {
            continue;
        }
        let ordinal = ordinal_base
            .checked_add(u32::try_from(index).map_err(|_| InspectionError::TooManyEntries)?)
            .ok_or(InspectionError::InvalidValue("export ordinal"))?;
        let target = if (directory_start as u32..directory_end as u32).contains(&function_rva) {
            ExportTarget::Forwarder(read_ascii_z(image, function_rva, directory_end)?)
        } else {
            checked_range(image, function_rva, 1)?;
            ExportTarget::Rva(function_rva)
        };
        if names.is_empty() {
            if exports.len() >= MAX_INSPECTED_ENTRIES {
                return Err(InspectionError::TooManyEntries);
            }
            exports
                .try_reserve(1)
                .map_err(|_| InspectionError::AllocationFailed)?;
            exports.push(ExportedSymbol {
                ordinal,
                name: None,
                target,
            });
        } else {
            for name in names {
                if exports.len() >= MAX_INSPECTED_ENTRIES {
                    return Err(InspectionError::TooManyEntries);
                }
                exports
                    .try_reserve(1)
                    .map_err(|_| InspectionError::AllocationFailed)?;
                exports.push(ExportedSymbol {
                    ordinal,
                    name: Some(name),
                    target: target.clone(),
                });
            }
        }
    }
    Ok((module_name, exports))
}

fn checked_table(
    image: &MappedImage,
    rva: u32,
    count: usize,
    item_size: usize,
    field: &'static str,
) -> Result<std::ops::Range<usize>, InspectionError> {
    if count == 0 {
        return Ok(0..0);
    }
    if rva == 0 {
        return Err(InspectionError::InvalidValue(field));
    }
    let size = count
        .checked_mul(item_size)
        .ok_or(InspectionError::TooManyEntries)?;
    checked_range(image, rva, size).map_err(|_| InspectionError::Truncated(field))
}
