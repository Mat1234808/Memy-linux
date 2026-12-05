// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright (C) 2026 Memy Linux contributors
//! Leitura segura dos cabeçalhos PE32+ x86-64 para a Etapa A do protótipo.
//!
//! Esta biblioteca analisa e mapeia imagens em buffers comuns. Ela não executa código PE.

use std::collections::HashSet;
use std::fmt;

mod inspect;
pub use inspect::{
    ExportTarget, ExportedSymbol, ImportExportInfo, ImportedModule, ImportedSymbol,
    InspectionError, inspect_imports_exports,
};

const DOS_SIGNATURE: &[u8; 2] = b"MZ";
const PE_SIGNATURE: &[u8; 4] = b"PE\0\0";
const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const PE32_PLUS_MAGIC: u16 = 0x020b;
const COFF_HEADER_SIZE: usize = 20;
const PE32_PLUS_MIN_SIZE: usize = 112;
const PE32_PLUS_DIRECTORY_COUNT_OFFSET: usize = 108;
const SECTION_HEADER_SIZE: usize = 40;
const MAX_SECTIONS: u16 = 96;
const BASE_RELOCATION_DIRECTORY_INDEX: usize = 5;
const IMAGE_FILE_RELOCS_STRIPPED: u16 = 0x0001;
const MAX_RELOCATION_ENTRIES: usize = 1_000_000;
pub const MAX_MAPPED_IMAGE_SIZE: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Truncated { field: &'static str },
    InvalidSignature { field: &'static str },
    InvalidOffset { field: &'static str },
    UnsupportedMachine(u16),
    UnsupportedOptionalHeader(u16),
    InvalidValue { field: &'static str },
    InvalidAlignment,
    TooManySections(u16),
    IntegerOverflow { field: &'static str },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { field } => write!(f, "arquivo truncado ao ler {field}"),
            Self::InvalidSignature { field } => write!(f, "assinatura inválida: {field}"),
            Self::InvalidOffset { field } => write!(f, "offset inválido: {field}"),
            Self::UnsupportedMachine(machine) => {
                write!(f, "arquitetura PE não suportada: 0x{machine:04x}")
            }
            Self::UnsupportedOptionalHeader(magic) => {
                write!(f, "Optional Header não suportado: 0x{magic:04x}")
            }
            Self::InvalidValue { field } => write!(f, "valor inconsistente em {field}"),
            Self::InvalidAlignment => write!(f, "alinhamento PE inválido"),
            Self::TooManySections(count) => {
                write!(f, "quantidade de seções acima do limite: {count}")
            }
            Self::IntegerOverflow { field } => write!(f, "overflow ao calcular {field}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionHeader {
    pub name: [u8; 8],
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub raw_size: u32,
    pub raw_offset: u32,
    pub characteristics: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeHeaders {
    pub machine: u16,
    pub section_count: u16,
    pub timestamp: u32,
    pub characteristics: u16,
    pub entry_point_rva: u32,
    pub image_base: u64,
    pub section_alignment: u32,
    pub file_alignment: u32,
    pub size_of_image: u32,
    pub size_of_headers: u32,
    pub data_directories: Vec<DataDirectory>,
    pub sections: Vec<SectionHeader>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDirectory {
    pub virtual_address: u32,
    pub size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapError {
    Parse(ParseError),
    ImageTooLarge {
        requested: usize,
        limit: usize,
    },
    AllocationFailed {
        requested: usize,
    },
    InvalidRange {
        section: Option<usize>,
        field: &'static str,
    },
    OverlappingSections {
        first: usize,
        second: usize,
    },
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => write!(f, "cabeçalhos PE inválidos: {error}"),
            Self::ImageTooLarge { requested, limit } => write!(
                f,
                "imagem PE pede {requested} bytes; limite configurado é {limit} bytes"
            ),
            Self::AllocationFailed { requested } => {
                write!(
                    f,
                    "não foi possível reservar {requested} bytes para a imagem PE"
                )
            }
            Self::InvalidRange {
                section: Some(index),
                field,
            } => {
                write!(f, "intervalo inválido em {field} da seção {index}")
            }
            Self::InvalidRange {
                section: None,
                field,
            } => {
                write!(f, "intervalo inválido nos {field} da imagem")
            }
            Self::OverlappingSections { first, second } => {
                write!(f, "seções {first} e {second} se sobrepõem na imagem")
            }
        }
    }
}

impl std::error::Error for MapError {}

impl From<ParseError> for MapError {
    fn from(error: ParseError) -> Self {
        Self::Parse(error)
    }
}

/// Imagem PE copiada para um buffer de dados não executável.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedImage {
    pub headers: PeHeaders,
    pub bytes: Vec<u8>,
    /// Base simulada usada nos cálculos de relocation; o Vec não é mapeado nessa VA.
    pub load_base: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelocationError {
    InvalidLoadBase(u64),
    AddressOverflow,
    MissingRelocations { from: u64, to: u64 },
    InvalidDirectory,
    DirectoryOutOfBounds,
    TruncatedBlock,
    InvalidBlockSize(u32),
    MisalignedBlock(u32),
    PageOutOfBounds(u32),
    UnsupportedType(u8),
    TargetOutOfBounds(u32),
    DuplicateTarget(u32),
    ValueOverflow(u32),
    TooManyEntries,
    AllocationFailed,
}

impl fmt::Display for RelocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLoadBase(base) => write!(f, "base de carga inválida: 0x{base:x}"),
            Self::AddressOverflow => write!(f, "overflow no intervalo da imagem carregada"),
            Self::MissingRelocations { from, to } => write!(
                f,
                "a imagem não tem relocations para mudar a base de 0x{from:x} para 0x{to:x}"
            ),
            Self::InvalidDirectory => write!(f, "diretório de relocations inconsistente"),
            Self::DirectoryOutOfBounds => write!(f, "diretório de relocations fora da imagem"),
            Self::TruncatedBlock => write!(f, "bloco de relocation truncado"),
            Self::InvalidBlockSize(size) => {
                write!(f, "tamanho inválido de bloco de relocation: {size}")
            }
            Self::MisalignedBlock(rva) => {
                write!(f, "bloco de relocation desalinhado em RVA 0x{rva:x}")
            }
            Self::PageOutOfBounds(rva) => {
                write!(f, "página de relocation fora da imagem: RVA 0x{rva:x}")
            }
            Self::UnsupportedType(kind) => write!(f, "tipo de relocation não suportado: {kind}"),
            Self::TargetOutOfBounds(rva) => {
                write!(f, "destino de relocation fora da imagem: RVA 0x{rva:x}")
            }
            Self::DuplicateTarget(rva) => {
                write!(f, "destino de relocation duplicado: RVA 0x{rva:x}")
            }
            Self::ValueOverflow(rva) => {
                write!(f, "overflow ao aplicar relocation em RVA 0x{rva:x}")
            }
            Self::TooManyEntries => write!(f, "tabela excede o limite de entradas de relocation"),
            Self::AllocationFailed => write!(f, "memória insuficiente para preparar relocations"),
        }
    }
}

impl std::error::Error for RelocationError {}

fn slice<'a>(
    data: &'a [u8],
    offset: usize,
    len: usize,
    field: &'static str,
) -> Result<&'a [u8], ParseError> {
    let end = offset
        .checked_add(len)
        .ok_or(ParseError::IntegerOverflow { field })?;
    data.get(offset..end).ok_or(ParseError::Truncated { field })
}

fn u16_at(data: &[u8], offset: usize, field: &'static str) -> Result<u16, ParseError> {
    let b = slice(data, offset, 2, field)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(data: &[u8], offset: usize, field: &'static str) -> Result<u32, ParseError> {
    let b = slice(data, offset, 4, field)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u64_at(data: &[u8], offset: usize, field: &'static str) -> Result<u64, ParseError> {
    let b = slice(data, offset, 8, field)?;
    Ok(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

/// Valida cabeçalhos DOS, COFF, PE32+ e a tabela de seções de um PE x86-64.
pub fn parse_headers(data: &[u8]) -> Result<PeHeaders, ParseError> {
    if slice(data, 0, 2, "assinatura DOS")? != DOS_SIGNATURE {
        return Err(ParseError::InvalidSignature { field: "DOS (MZ)" });
    }
    let pe_offset_u32 = u32_at(data, 0x3c, "e_lfanew")?;
    let pe_offset = usize::try_from(pe_offset_u32)
        .map_err(|_| ParseError::InvalidOffset { field: "e_lfanew" })?;
    if pe_offset < 0x40 {
        return Err(ParseError::InvalidOffset { field: "e_lfanew" });
    }
    if slice(data, pe_offset, 4, "assinatura PE")? != PE_SIGNATURE {
        return Err(ParseError::InvalidSignature { field: "PE" });
    }
    let coff = pe_offset
        .checked_add(4)
        .ok_or(ParseError::IntegerOverflow { field: "COFF" })?;
    slice(data, coff, COFF_HEADER_SIZE, "cabeçalho COFF")?;
    let machine = u16_at(data, coff, "Machine")?;
    if machine != IMAGE_FILE_MACHINE_AMD64 {
        return Err(ParseError::UnsupportedMachine(machine));
    }
    let section_count = u16_at(data, coff + 2, "NumberOfSections")?;
    if section_count == 0 {
        return Err(ParseError::InvalidValue {
            field: "NumberOfSections",
        });
    }
    if section_count > MAX_SECTIONS {
        return Err(ParseError::TooManySections(section_count));
    }
    let timestamp = u32_at(data, coff + 4, "TimeDateStamp")?;
    let optional_size = usize::from(u16_at(data, coff + 16, "SizeOfOptionalHeader")?);
    let characteristics = u16_at(data, coff + 18, "Characteristics")?;
    if optional_size < PE32_PLUS_MIN_SIZE {
        return Err(ParseError::Truncated {
            field: "Optional Header PE32+",
        });
    }
    let optional = coff
        .checked_add(COFF_HEADER_SIZE)
        .ok_or(ParseError::IntegerOverflow {
            field: "Optional Header",
        })?;
    slice(data, optional, optional_size, "Optional Header")?;
    let magic = u16_at(data, optional, "OptionalHeader.Magic")?;
    if magic != PE32_PLUS_MAGIC {
        return Err(ParseError::UnsupportedOptionalHeader(magic));
    }

    let entry_point_rva = u32_at(data, optional + 16, "AddressOfEntryPoint")?;
    let image_base = u64_at(data, optional + 24, "ImageBase")?;
    let section_alignment = u32_at(data, optional + 32, "SectionAlignment")?;
    let file_alignment = u32_at(data, optional + 36, "FileAlignment")?;
    let size_of_image = u32_at(data, optional + 56, "SizeOfImage")?;
    let size_of_headers = u32_at(data, optional + 60, "SizeOfHeaders")?;
    let number_of_rva_and_sizes = u32_at(
        data,
        optional + PE32_PLUS_DIRECTORY_COUNT_OFFSET,
        "NumberOfRvaAndSizes",
    )?;
    if section_alignment == 0
        || file_alignment == 0
        || !section_alignment.is_power_of_two()
        || !file_alignment.is_power_of_two()
    {
        return Err(ParseError::InvalidAlignment);
    }
    if !(0x200..=0x10000).contains(&file_alignment)
        || section_alignment < file_alignment
        || (section_alignment < 0x1000 && section_alignment != file_alignment)
    {
        return Err(ParseError::InvalidAlignment);
    }
    if image_base % 0x10000 != 0 {
        return Err(ParseError::InvalidValue { field: "ImageBase" });
    }
    if size_of_image == 0
        || size_of_image > 0x8000_0000
        || size_of_image % section_alignment != 0
        || size_of_headers == 0
        || size_of_headers % file_alignment != 0
        || size_of_headers > size_of_image
    {
        return Err(ParseError::InvalidValue {
            field: "SizeOfImage/SizeOfHeaders",
        });
    }
    let available_directories = (optional_size - PE32_PLUS_MIN_SIZE) / 8;
    if number_of_rva_and_sizes as usize > available_directories {
        return Err(ParseError::InvalidValue {
            field: "NumberOfRvaAndSizes",
        });
    }
    if entry_point_rva != 0 && entry_point_rva >= size_of_image {
        return Err(ParseError::InvalidValue {
            field: "AddressOfEntryPoint",
        });
    }

    let mut data_directories = Vec::with_capacity(number_of_rva_and_sizes as usize);
    for index in 0..number_of_rva_and_sizes as usize {
        let directory_offset = optional + PE32_PLUS_MIN_SIZE + index * 8;
        data_directories.push(DataDirectory {
            virtual_address: u32_at(data, directory_offset, "DataDirectory.VirtualAddress")?,
            size: u32_at(data, directory_offset + 4, "DataDirectory.Size")?,
        });
    }

    let section_table = optional
        .checked_add(optional_size)
        .ok_or(ParseError::IntegerOverflow {
            field: "tabela de seções",
        })?;
    let table_size = usize::from(section_count)
        .checked_mul(SECTION_HEADER_SIZE)
        .ok_or(ParseError::IntegerOverflow {
            field: "tabela de seções",
        })?;
    slice(data, section_table, table_size, "tabela de seções")?;
    let table_end = section_table
        .checked_add(table_size)
        .ok_or(ParseError::IntegerOverflow {
            field: "tabela de seções",
        })?;
    if (size_of_headers as usize) < table_end || (size_of_headers as usize) > data.len() {
        return Err(ParseError::InvalidValue {
            field: "SizeOfHeaders",
        });
    }

    let mut sections = Vec::with_capacity(usize::from(section_count));
    for index in 0..usize::from(section_count) {
        let offset = section_table + index * SECTION_HEADER_SIZE;
        let mut name = [0u8; 8];
        name.copy_from_slice(slice(data, offset, 8, "Section.Name")?);
        let virtual_size = u32_at(data, offset + 8, "Section.VirtualSize")?;
        let virtual_address = u32_at(data, offset + 12, "Section.VirtualAddress")?;
        let raw_size = u32_at(data, offset + 16, "Section.SizeOfRawData")?;
        let raw_offset = u32_at(data, offset + 20, "Section.PointerToRawData")?;
        let raw_end = raw_offset
            .checked_add(raw_size)
            .ok_or(ParseError::IntegerOverflow {
                field: "intervalo raw da seção",
            })?;
        if raw_size > 0
            && (raw_offset % file_alignment != 0
                || raw_size % file_alignment != 0
                || raw_offset < size_of_headers
                || u64::from(raw_end) > data.len() as u64)
        {
            return Err(ParseError::InvalidOffset {
                field: "dados raw da seção",
            });
        }
        let virtual_extent = virtual_size.max(raw_size);
        let virtual_end =
            virtual_address
                .checked_add(virtual_extent)
                .ok_or(ParseError::IntegerOverflow {
                    field: "intervalo virtual da seção",
                })?;
        if virtual_extent > 0
            && (virtual_address % section_alignment != 0
                || virtual_address < size_of_headers
                || virtual_end > size_of_image)
        {
            return Err(ParseError::InvalidValue {
                field: "intervalo virtual da seção",
            });
        }
        sections.push(SectionHeader {
            name,
            virtual_size,
            virtual_address,
            raw_size,
            raw_offset,
            characteristics: u32_at(data, offset + 36, "Section.Characteristics")?,
        });
    }

    Ok(PeHeaders {
        machine,
        section_count,
        timestamp,
        characteristics,
        entry_point_rva,
        image_base,
        section_alignment,
        file_alignment,
        size_of_image,
        size_of_headers,
        data_directories,
        sections,
    })
}

/// Analisa e mapeia a imagem, limitando a alocação a 256 MiB.
pub fn map_image(data: &[u8]) -> Result<MappedImage, MapError> {
    map_image_with_limit(data, MAX_MAPPED_IMAGE_SIZE)
}

/// Analisa e mapeia a imagem usando o limite de alocação fornecido pelo chamador.
pub fn map_image_with_limit(data: &[u8], limit: usize) -> Result<MappedImage, MapError> {
    let headers = parse_headers(data)?;
    let image_size =
        usize::try_from(headers.size_of_image).map_err(|_| MapError::ImageTooLarge {
            requested: usize::MAX,
            limit,
        })?;
    if image_size > limit {
        return Err(MapError::ImageTooLarge {
            requested: image_size,
            limit,
        });
    }

    // Detecta seções sobrepostas antes de copiar qualquer dado.
    for second in 0..headers.sections.len() {
        let section = &headers.sections[second];
        let extent = section.virtual_size.max(section.raw_size);
        if extent == 0 {
            continue;
        }
        let start = section.virtual_address;
        let end = start.checked_add(extent).ok_or(MapError::InvalidRange {
            section: Some(second),
            field: "virtual",
        })?;
        for (first, other) in headers.sections.iter().enumerate().take(second) {
            let other_extent = other.virtual_size.max(other.raw_size);
            if other_extent == 0 {
                continue;
            }
            let other_end =
                other
                    .virtual_address
                    .checked_add(other_extent)
                    .ok_or(MapError::InvalidRange {
                        section: Some(first),
                        field: "virtual",
                    })?;
            if start < other_end && other.virtual_address < end {
                return Err(MapError::OverlappingSections { first, second });
            }
        }
    }

    let headers_size =
        usize::try_from(headers.size_of_headers).map_err(|_| MapError::InvalidRange {
            section: None,
            field: "cabeçalhos",
        })?;
    let source_headers = data.get(..headers_size).ok_or(MapError::InvalidRange {
        section: None,
        field: "cabeçalhos",
    })?;

    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(image_size)
        .map_err(|_| MapError::AllocationFailed {
            requested: image_size,
        })?;
    bytes.resize(image_size, 0);
    bytes[..headers_size].copy_from_slice(source_headers);

    for (index, section) in headers.sections.iter().enumerate() {
        let raw_size = usize::try_from(section.raw_size).map_err(|_| MapError::InvalidRange {
            section: Some(index),
            field: "raw",
        })?;
        if raw_size == 0 {
            continue;
        }
        let raw_offset =
            usize::try_from(section.raw_offset).map_err(|_| MapError::InvalidRange {
                section: Some(index),
                field: "raw",
            })?;
        let virtual_address =
            usize::try_from(section.virtual_address).map_err(|_| MapError::InvalidRange {
                section: Some(index),
                field: "virtual",
            })?;
        let raw_end = raw_offset
            .checked_add(raw_size)
            .ok_or(MapError::InvalidRange {
                section: Some(index),
                field: "raw",
            })?;
        let virtual_end = virtual_address
            .checked_add(raw_size)
            .ok_or(MapError::InvalidRange {
                section: Some(index),
                field: "virtual",
            })?;
        let source = data
            .get(raw_offset..raw_end)
            .ok_or(MapError::InvalidRange {
                section: Some(index),
                field: "raw",
            })?;
        let destination =
            bytes
                .get_mut(virtual_address..virtual_end)
                .ok_or(MapError::InvalidRange {
                    section: Some(index),
                    field: "virtual",
                })?;
        destination.copy_from_slice(source);
    }

    let load_base = headers.image_base;
    Ok(MappedImage {
        headers,
        bytes,
        load_base,
    })
}

/// Aplica relocations suportadas ao buffer, sem executar nem mudar permissões de memória.
/// A operação é transacional: em caso de erro, os bytes da imagem permanecem inalterados.
pub fn apply_relocations(image: &mut MappedImage, new_base: u64) -> Result<(), RelocationError> {
    if new_base % 0x10000 != 0 {
        return Err(RelocationError::InvalidLoadBase(new_base));
    }
    new_base
        .checked_add(u64::from(image.headers.size_of_image))
        .ok_or(RelocationError::AddressOverflow)?;

    let old_base = image.load_base;
    let delta = i128::from(new_base) - i128::from(old_base);
    let directory = image
        .headers
        .data_directories
        .get(BASE_RELOCATION_DIRECTORY_INDEX);
    let Some(directory) = directory else {
        return no_relocation_result(image, old_base, new_base, delta);
    };
    if directory.virtual_address == 0 && directory.size == 0 {
        return no_relocation_result(image, old_base, new_base, delta);
    }
    if directory.virtual_address == 0
        || directory.size == 0
        || image.headers.characteristics & IMAGE_FILE_RELOCS_STRIPPED != 0
    {
        return Err(RelocationError::InvalidDirectory);
    }

    let start = usize::try_from(directory.virtual_address)
        .map_err(|_| RelocationError::DirectoryOutOfBounds)?;
    let size =
        usize::try_from(directory.size).map_err(|_| RelocationError::DirectoryOutOfBounds)?;
    let end = start
        .checked_add(size)
        .ok_or(RelocationError::DirectoryOutOfBounds)?;
    if start % 4 != 0 || image.bytes.get(start..end).is_none() {
        return Err(RelocationError::DirectoryOutOfBounds);
    }

    let mut updates: Vec<(usize, u64)> = Vec::new();
    let mut targets = HashSet::new();
    let mut cursor = start;
    let mut entry_count = 0usize;
    while cursor < end {
        if end - cursor < 8 {
            return Err(RelocationError::TruncatedBlock);
        }
        let page_rva = read_u32(&image.bytes, cursor)?;
        let block_size = read_u32(&image.bytes, cursor + 4)?;
        if page_rva % 0x1000 != 0 {
            return Err(RelocationError::MisalignedBlock(page_rva));
        }
        if u64::from(page_rva) >= image.bytes.len() as u64 {
            return Err(RelocationError::PageOutOfBounds(page_rva));
        }
        if block_size < 8 || block_size % 2 != 0 {
            return Err(RelocationError::InvalidBlockSize(block_size));
        }
        let block_size = usize::try_from(block_size)
            .map_err(|_| RelocationError::InvalidBlockSize(block_size))?;
        let block_end = cursor
            .checked_add(block_size)
            .ok_or(RelocationError::InvalidBlockSize(block_size as u32))?;
        if block_end > end {
            return Err(RelocationError::TruncatedBlock);
        }
        if block_end < end && block_end % 4 != 0 {
            return Err(RelocationError::MisalignedBlock(block_end as u32));
        }

        let mut entry = cursor + 8;
        while entry < block_end {
            entry_count += 1;
            if entry_count > MAX_RELOCATION_ENTRIES {
                return Err(RelocationError::TooManyEntries);
            }
            let encoded = read_u16(&image.bytes, entry)?;
            let kind = (encoded >> 12) as u8;
            let offset = u32::from(encoded & 0x0fff);
            match kind {
                0 => {} // IMAGE_REL_BASED_ABSOLUTE: alinhamento/preenchimento.
                10 => {
                    let rva = page_rva
                        .checked_add(offset)
                        .ok_or(RelocationError::TargetOutOfBounds(page_rva))?;
                    let target = usize::try_from(rva)
                        .map_err(|_| RelocationError::TargetOutOfBounds(rva))?;
                    let target_end = target
                        .checked_add(8)
                        .ok_or(RelocationError::TargetOutOfBounds(rva))?;
                    let value_bytes = image
                        .bytes
                        .get(target..target_end)
                        .ok_or(RelocationError::TargetOutOfBounds(rva))?;
                    targets
                        .try_reserve(1)
                        .map_err(|_| RelocationError::AllocationFailed)?;
                    if !targets.insert(rva) {
                        return Err(RelocationError::DuplicateTarget(rva));
                    }
                    let value = u64::from_le_bytes([
                        value_bytes[0],
                        value_bytes[1],
                        value_bytes[2],
                        value_bytes[3],
                        value_bytes[4],
                        value_bytes[5],
                        value_bytes[6],
                        value_bytes[7],
                    ]);
                    let relocated = i128::from(value) + delta;
                    let relocated = u64::try_from(relocated)
                        .map_err(|_| RelocationError::ValueOverflow(rva))?;
                    updates
                        .try_reserve(1)
                        .map_err(|_| RelocationError::AllocationFailed)?;
                    updates.push((target, relocated));
                }
                other => return Err(RelocationError::UnsupportedType(other)),
            }
            entry += 2;
        }
        cursor = block_end;
    }

    for (offset, value) in updates {
        image.bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    image.load_base = new_base;
    Ok(())
}

fn no_relocation_result(
    image: &mut MappedImage,
    old_base: u64,
    new_base: u64,
    delta: i128,
) -> Result<(), RelocationError> {
    if delta != 0 {
        return Err(RelocationError::MissingRelocations {
            from: old_base,
            to: new_base,
        });
    }
    image.load_base = new_base;
    Ok(())
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, RelocationError> {
    let bytes = data
        .get(offset..offset + 2)
        .ok_or(RelocationError::TruncatedBlock)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, RelocationError> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or(RelocationError::TruncatedBlock)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PE_OFFSET: usize = 0x80;
    const COFF: usize = PE_OFFSET + 4;
    const OPTIONAL: usize = COFF + COFF_HEADER_SIZE;
    const SECTION: usize = OPTIONAL + 240;
    const RELOCATION_DIRECTORY: usize = OPTIONAL + PE32_PLUS_MIN_SIZE + 5 * 8;
    const RELOCATION_RVA: u32 = 0x1020;
    const RELOCATION_RAW_OFFSET: usize = 0x220;
    const RELOCATION_TARGET_RVA: u32 = 0x1080;
    const RELOCATION_TARGET_RAW_OFFSET: usize = 0x280;
    const EXPORT_DIRECTORY_RVA: u32 = 0x1100;
    const IMPORT_DIRECTORY_RVA: u32 = 0x1100;

    fn put_u16(data: &mut [u8], offset: usize, value: u16) {
        data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u32(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u64(data: &mut [u8], offset: usize, value: u64) {
        data[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    /// Fixture PE32+ mínima montada nos testes; não usa executáveis de terceiros.
    fn valid_pe() -> Vec<u8> {
        let mut data = vec![0u8; 0x400];
        data[0..2].copy_from_slice(b"MZ");
        put_u32(&mut data, 0x3c, PE_OFFSET as u32);
        data[PE_OFFSET..PE_OFFSET + 4].copy_from_slice(b"PE\0\0");
        put_u16(&mut data, COFF, IMAGE_FILE_MACHINE_AMD64);
        put_u16(&mut data, COFF + 2, 1);
        put_u32(&mut data, COFF + 4, 0x1234_5678);
        put_u16(&mut data, COFF + 16, 240);
        put_u16(&mut data, COFF + 18, 0x0022);
        put_u16(&mut data, OPTIONAL, PE32_PLUS_MAGIC);
        put_u32(&mut data, OPTIONAL + 16, 0x1000);
        put_u64(&mut data, OPTIONAL + 24, 0x0000_0001_4000_0000);
        put_u32(&mut data, OPTIONAL + 32, 0x1000);
        put_u32(&mut data, OPTIONAL + 36, 0x200);
        put_u32(&mut data, OPTIONAL + 56, 0x2000);
        put_u32(&mut data, OPTIONAL + 60, 0x200);
        data[SECTION..SECTION + 5].copy_from_slice(b".text");
        put_u32(&mut data, SECTION + 8, 0x200);
        put_u32(&mut data, SECTION + 12, 0x1000);
        put_u32(&mut data, SECTION + 16, 0x200);
        put_u32(&mut data, SECTION + 20, 0x200);
        put_u32(&mut data, SECTION + 36, 0x6000_0020);
        data
    }

    fn pe_with_relocations(entries: &[u16]) -> Vec<u8> {
        let mut data = valid_pe();
        let block_size = 8 + (entries.len() as u32) * 2;
        put_u32(&mut data, OPTIONAL + PE32_PLUS_DIRECTORY_COUNT_OFFSET, 6);
        put_u32(&mut data, RELOCATION_DIRECTORY, RELOCATION_RVA);
        put_u32(&mut data, RELOCATION_DIRECTORY + 4, block_size);
        put_u32(&mut data, RELOCATION_RAW_OFFSET, 0x1000);
        put_u32(&mut data, RELOCATION_RAW_OFFSET + 4, block_size);
        for (index, entry) in entries.iter().enumerate() {
            put_u16(&mut data, RELOCATION_RAW_OFFSET + 8 + index * 2, *entry);
        }
        put_u64(
            &mut data,
            RELOCATION_TARGET_RAW_OFFSET,
            0x0000_0001_4000_2000,
        );
        data
    }

    fn pe_with_imports() -> Vec<u8> {
        let mut data = valid_pe();
        put_u32(&mut data, OPTIONAL + PE32_PLUS_DIRECTORY_COUNT_OFFSET, 2);
        put_u32(
            &mut data,
            OPTIONAL + PE32_PLUS_MIN_SIZE + 8,
            IMPORT_DIRECTORY_RVA,
        );
        put_u32(&mut data, OPTIONAL + PE32_PLUS_MIN_SIZE + 12, 40);

        let descriptor = 0x300;
        put_u32(&mut data, descriptor, 0x1140);
        put_u32(&mut data, descriptor + 12, 0x1180);
        put_u32(&mut data, descriptor + 16, 0x1160);
        put_u64(&mut data, 0x340, 0x11a0);
        put_u64(&mut data, 0x348, 0x8000_0000_0000_0007);
        put_u64(&mut data, 0x350, 0);
        data[0x380..0x38d].copy_from_slice(b"kernel32.dll\0");
        put_u16(&mut data, 0x3a0, 5);
        data[0x3a2..0x3ae].copy_from_slice(b"ExitProcess\0");
        data
    }

    fn pe_with_exports() -> Vec<u8> {
        let mut data = valid_pe();
        put_u32(&mut data, OPTIONAL + PE32_PLUS_DIRECTORY_COUNT_OFFSET, 1);
        put_u32(
            &mut data,
            OPTIONAL + PE32_PLUS_MIN_SIZE,
            EXPORT_DIRECTORY_RVA,
        );
        put_u32(&mut data, OPTIONAL + PE32_PLUS_MIN_SIZE + 4, 0x80);

        let directory = 0x300;
        put_u32(&mut data, directory + 12, 0x1180);
        put_u32(&mut data, directory + 16, 1);
        put_u32(&mut data, directory + 20, 2);
        put_u32(&mut data, directory + 24, 1);
        put_u32(&mut data, directory + 28, 0x1128);
        put_u32(&mut data, directory + 32, 0x1130);
        put_u32(&mut data, directory + 36, 0x1134);
        put_u32(&mut data, 0x328, 0x1000);
        put_u32(&mut data, 0x32c, 0x1140);
        put_u32(&mut data, 0x330, 0x1160);
        put_u16(&mut data, 0x334, 0);
        data[0x340..0x34b].copy_from_slice(b"other.Func\0");
        data[0x360..0x366].copy_from_slice(b"Start\0");
        data[0x380..0x388].copy_from_slice(b"memy.dll");
        data[0x388] = 0;
        data
    }

    #[test]
    fn parses_minimal_amd64_pe32_plus() {
        let headers = parse_headers(&valid_pe()).expect("fixture válida");
        assert_eq!(headers.machine, IMAGE_FILE_MACHINE_AMD64);
        assert_eq!(headers.section_count, 1);
        assert_eq!(headers.entry_point_rva, 0x1000);
        assert_eq!(headers.image_base, 0x0000_0001_4000_0000);
        assert_eq!(&headers.sections[0].name[..5], b".text");
    }

    #[test]
    fn rejects_truncated_dos_header_and_bad_signatures() {
        assert!(matches!(
            parse_headers(b"MZ"),
            Err(ParseError::Truncated { .. })
        ));
        let mut data = valid_pe();
        data[0] = b'X';
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidSignature { field: "DOS (MZ)" })
        );
        let mut data = valid_pe();
        data[PE_OFFSET] = b'X';
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidSignature { field: "PE" })
        );
    }

    #[test]
    fn rejects_pe_offset_outside_file() {
        let mut data = valid_pe();
        put_u32(&mut data, 0x3c, u32::MAX);
        assert!(matches!(
            parse_headers(&data),
            Err(ParseError::Truncated {
                field: "assinatura PE"
            })
        ));
    }

    #[test]
    fn rejects_non_amd64_and_non_pe32_plus() {
        let mut data = valid_pe();
        put_u16(&mut data, COFF, 0x014c);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::UnsupportedMachine(0x014c))
        );
        let mut data = valid_pe();
        put_u16(&mut data, OPTIONAL, 0x010b);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::UnsupportedOptionalHeader(0x010b))
        );
    }

    #[test]
    fn rejects_invalid_alignment_and_section_table() {
        let mut data = valid_pe();
        put_u32(&mut data, OPTIONAL + 32, 3);
        assert_eq!(parse_headers(&data), Err(ParseError::InvalidAlignment));
        let mut data = valid_pe();
        put_u16(&mut data, COFF + 16, u16::MAX);
        assert!(matches!(
            parse_headers(&data),
            Err(ParseError::Truncated {
                field: "Optional Header"
            })
        ));
        let mut data = valid_pe();
        put_u16(&mut data, COFF + 16, 0x348);
        assert!(matches!(
            parse_headers(&data),
            Err(ParseError::Truncated {
                field: "tabela de seções"
            })
        ));
        let mut data = valid_pe();
        put_u16(&mut data, COFF + 2, 9);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidValue {
                field: "SizeOfHeaders"
            })
        );
    }

    #[test]
    fn rejects_section_raw_data_outside_file() {
        let mut data = valid_pe();
        put_u32(&mut data, SECTION + 20, 0x400);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidOffset {
                field: "dados raw da seção"
            })
        );
    }

    #[test]
    fn rejects_invalid_optional_header_size_and_zero_sections() {
        let mut data = valid_pe();
        put_u16(&mut data, COFF + 16, 100);
        assert!(matches!(
            parse_headers(&data),
            Err(ParseError::Truncated {
                field: "Optional Header PE32+"
            })
        ));
        let mut data = valid_pe();
        put_u16(&mut data, COFF + 2, 0);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidValue {
                field: "NumberOfSections"
            })
        );
    }

    #[test]
    fn validates_alignment_image_base_and_directory_count() {
        let mut data = valid_pe();
        put_u32(&mut data, OPTIONAL + 36, 0x100);
        assert_eq!(parse_headers(&data), Err(ParseError::InvalidAlignment));
        let mut data = valid_pe();
        put_u64(&mut data, OPTIONAL + 24, 0x0000_0001_4000_0001);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidValue { field: "ImageBase" })
        );
        let mut data = valid_pe();
        put_u32(&mut data, OPTIONAL + PE32_PLUS_DIRECTORY_COUNT_OFFSET, 17);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidValue {
                field: "NumberOfRvaAndSizes"
            })
        );
    }

    #[test]
    fn rejects_invalid_entry_point_and_image_size() {
        let mut data = valid_pe();
        put_u32(&mut data, OPTIONAL + 16, 0x2000);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidValue {
                field: "AddressOfEntryPoint"
            })
        );
        let mut data = valid_pe();
        put_u32(&mut data, OPTIONAL + 56, 0x1000);
        put_u32(&mut data, OPTIONAL + 16, 0);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidValue {
                field: "intervalo virtual da seção"
            })
        );
        let mut data = valid_pe();
        put_u32(&mut data, OPTIONAL + 56, 0x8000_1000);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidValue {
                field: "SizeOfImage/SizeOfHeaders"
            })
        );
    }

    #[test]
    fn rejects_misaligned_or_overflowing_section_intervals() {
        let mut data = valid_pe();
        put_u32(&mut data, SECTION + 16, 0x201);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::InvalidOffset {
                field: "dados raw da seção"
            })
        );
        let mut data = valid_pe();
        put_u32(&mut data, SECTION + 20, 0xffff_fe00);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::IntegerOverflow {
                field: "intervalo raw da seção"
            })
        );
        let mut data = valid_pe();
        put_u32(&mut data, SECTION + 12, 0xffff_f000);
        put_u32(&mut data, SECTION + 8, 0x2000);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::IntegerOverflow {
                field: "intervalo virtual da seção"
            })
        );
    }

    #[test]
    fn maps_headers_and_sections_into_zero_filled_image() {
        let mut data = valid_pe();
        data[0x200..0x400].fill(0xA5);
        put_u32(&mut data, SECTION + 8, 0x400);

        let mapped = map_image(&data).expect("fixture mapeada");
        assert_eq!(mapped.bytes.len(), 0x2000);
        assert_eq!(&mapped.bytes[..0x200], &data[..0x200]);
        assert!(
            mapped.bytes[0x1000..0x1200]
                .iter()
                .all(|byte| *byte == 0xA5)
        );
        assert!(mapped.bytes[0x1200..0x1400].iter().all(|byte| *byte == 0));
        assert!(mapped.bytes[0x1400..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn maps_raw_data_larger_than_virtual_size() {
        let mut data = valid_pe();
        data[0x200..0x400].fill(0x5A);
        put_u32(&mut data, SECTION + 8, 0x100);

        let mapped = map_image(&data).expect("fixture mapeada");
        assert!(
            mapped.bytes[0x1000..0x1200]
                .iter()
                .all(|byte| *byte == 0x5A)
        );
    }

    #[test]
    fn enforces_default_and_caller_selected_image_limits() {
        let mut data = valid_pe();
        put_u32(
            &mut data,
            OPTIONAL + 56,
            (MAX_MAPPED_IMAGE_SIZE as u32) + 0x1000,
        );
        assert_eq!(
            map_image(&data),
            Err(MapError::ImageTooLarge {
                requested: MAX_MAPPED_IMAGE_SIZE + 0x1000,
                limit: MAX_MAPPED_IMAGE_SIZE
            })
        );

        let data = valid_pe();
        assert_eq!(
            map_image_with_limit(&data, 0x1000),
            Err(MapError::ImageTooLarge {
                requested: 0x2000,
                limit: 0x1000
            })
        );
        assert!(map_image_with_limit(&data, 0x2000).is_ok());
    }

    #[test]
    fn rejects_overlapping_virtual_sections() {
        let mut data = valid_pe();
        data.copy_within(
            SECTION..SECTION + SECTION_HEADER_SIZE,
            SECTION + SECTION_HEADER_SIZE,
        );
        put_u16(&mut data, COFF + 2, 2);

        assert_eq!(
            map_image(&data),
            Err(MapError::OverlappingSections {
                first: 0,
                second: 1
            })
        );
    }

    #[test]
    fn applies_dir64_relocation_and_ignores_absolute_padding() {
        let data = pe_with_relocations(&[0xA080, 0x0000]);
        let mut image = map_image(&data).expect("fixture mapeada");
        let preferred = image.headers.image_base;

        apply_relocations(&mut image, preferred + 0x10000).expect("relocation aplicada");

        assert_eq!(image.load_base, preferred + 0x10000);
        assert_eq!(
            u64::from_le_bytes(
                image.bytes[RELOCATION_TARGET_RVA as usize..RELOCATION_TARGET_RVA as usize + 8]
                    .try_into()
                    .expect("8 bytes")
            ),
            0x0000_0001_4001_2000
        );
    }

    #[test]
    fn applies_negative_delta_and_allows_preferred_base_without_relocations() {
        let data = pe_with_relocations(&[0xA080, 0x0000]);
        let mut image = map_image(&data).expect("fixture mapeada");
        let preferred = image.headers.image_base;
        apply_relocations(&mut image, preferred - 0x10000).expect("delta negativo aplicado");
        assert_eq!(
            u64::from_le_bytes(
                image.bytes[RELOCATION_TARGET_RVA as usize..RELOCATION_TARGET_RVA as usize + 8]
                    .try_into()
                    .expect("8 bytes")
            ),
            0x0000_0001_3fff_2000
        );

        let mut image = map_image(&valid_pe()).expect("fixture sem diretório mapeada");
        let preferred = image.headers.image_base;
        apply_relocations(&mut image, preferred).expect("base preferida não exige ajuste");
    }

    #[test]
    fn rejects_changing_base_when_relocations_are_missing() {
        let mut image = map_image(&valid_pe()).expect("fixture mapeada");
        let original = image.bytes.clone();
        let preferred = image.headers.image_base;
        assert_eq!(
            apply_relocations(&mut image, preferred + 0x10000),
            Err(RelocationError::MissingRelocations {
                from: preferred,
                to: preferred + 0x10000
            })
        );
        assert_eq!(image.bytes, original);
    }

    #[test]
    fn rejects_unsupported_types_and_bad_targets_without_partial_changes() {
        let data = pe_with_relocations(&[0xA080, 0x7000]);
        let mut image = map_image(&data).expect("fixture mapeada");
        let original = image.bytes.clone();
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::UnsupportedType(7))
        );
        assert_eq!(image.bytes, original);

        let data = pe_with_relocations(&[0xAFFC, 0x0000]);
        let mut image = map_image(&data).expect("fixture mapeada");
        let original = image.bytes.clone();
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::TargetOutOfBounds(0x1ffc))
        );
        assert_eq!(image.bytes, original);
    }

    #[test]
    fn rejects_malformed_relocation_directory_and_duplicate_targets() {
        let mut data = pe_with_relocations(&[0xA080, 0x0000]);
        put_u32(&mut data, RELOCATION_DIRECTORY + 4, 16);
        let mut image = map_image(&data).expect("fixture mapeada");
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::TruncatedBlock)
        );

        let data = pe_with_relocations(&[0xA080, 0xA080]);
        let mut image = map_image(&data).expect("fixture mapeada");
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::DuplicateTarget(RELOCATION_TARGET_RVA))
        );

        let mut data = valid_pe();
        put_u32(&mut data, OPTIONAL + PE32_PLUS_DIRECTORY_COUNT_OFFSET, 6);
        put_u32(&mut data, RELOCATION_DIRECTORY, RELOCATION_RVA);
        let mut image = map_image(&data).expect("fixture mapeada");
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::InvalidDirectory)
        );
    }

    #[test]
    fn rejects_bad_block_sizes_alignment_and_directory_bounds() {
        let mut data = pe_with_relocations(&[]);
        put_u32(&mut data, RELOCATION_RAW_OFFSET + 4, 6);
        let mut image = map_image(&data).expect("fixture mapeada");
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::InvalidBlockSize(6))
        );

        let mut data = pe_with_relocations(&[]);
        put_u32(&mut data, RELOCATION_RAW_OFFSET, 0x1001);
        let mut image = map_image(&data).expect("fixture mapeada");
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::MisalignedBlock(0x1001))
        );

        let mut data = pe_with_relocations(&[]);
        put_u32(&mut data, RELOCATION_RAW_OFFSET, 0x2000);
        let mut image = map_image(&data).expect("fixture mapeada");
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::PageOutOfBounds(0x2000))
        );

        let mut data = pe_with_relocations(&[]);
        put_u32(&mut data, RELOCATION_DIRECTORY, 0x1ff8);
        put_u32(&mut data, RELOCATION_DIRECTORY + 4, 16);
        let mut image = map_image(&data).expect("fixture mapeada");
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::DirectoryOutOfBounds)
        );
    }

    #[test]
    fn rejects_stripped_relocations_when_changing_base() {
        let mut data = valid_pe();
        put_u16(&mut data, COFF + 18, 0x0023);
        let mut image = map_image(&data).expect("fixture mapeada");
        let old_base = image.load_base;
        let new_base = old_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::MissingRelocations {
                from: old_base,
                to: new_base
            })
        );
    }

    #[test]
    fn lists_imports_by_name_and_ordinal() {
        let image = map_image(&pe_with_imports()).expect("fixture de imports mapeada");
        let info = inspect_imports_exports(&image).expect("imports inspecionados");
        assert_eq!(info.imports.len(), 1);
        assert_eq!(info.imports[0].name, "kernel32.dll");
        assert_eq!(
            info.imports[0].symbols,
            vec![
                ImportedSymbol::Name {
                    hint: 5,
                    name: "ExitProcess".to_owned()
                },
                ImportedSymbol::Ordinal(7)
            ]
        );
        assert!(info.exports.is_empty());
    }

    #[test]
    fn lists_named_and_ordinal_exports_and_forwarders() {
        let image = map_image(&pe_with_exports()).expect("fixture de exports mapeada");
        let info = inspect_imports_exports(&image).expect("exports inspecionados");
        assert_eq!(info.exported_module_name.as_deref(), Some("memy.dll"));
        assert_eq!(
            info.exports,
            vec![
                ExportedSymbol {
                    ordinal: 1,
                    name: Some("Start".to_owned()),
                    target: ExportTarget::Rva(0x1000)
                },
                ExportedSymbol {
                    ordinal: 2,
                    name: None,
                    target: ExportTarget::Forwarder("other.Func".to_owned())
                }
            ]
        );
        assert!(info.imports.is_empty());
    }

    #[test]
    fn returns_empty_inspection_when_directories_are_absent() {
        let image = map_image(&valid_pe()).expect("fixture sem diretórios mapeada");
        assert_eq!(
            inspect_imports_exports(&image),
            Ok(ImportExportInfo::default())
        );
    }

    #[test]
    fn rejects_truncated_imports_and_invalid_references() {
        let mut data = pe_with_imports();
        put_u32(&mut data, OPTIONAL + PE32_PLUS_MIN_SIZE + 12, 20);
        let image = map_image(&data).expect("fixture mapeada");
        assert_eq!(
            inspect_imports_exports(&image),
            Err(InspectionError::MissingTerminator("import descriptors"))
        );

        let mut data = pe_with_imports();
        put_u32(&mut data, 0x30c, 0x2000);
        let image = map_image(&data).expect("fixture mapeada");
        assert_eq!(
            inspect_imports_exports(&image),
            Err(InspectionError::InvalidRva(0x2000))
        );

        let mut data = pe_with_imports();
        put_u64(&mut data, 0x340, 0x8000_0000_0001_0007);
        let image = map_image(&data).expect("fixture mapeada");
        assert_eq!(
            inspect_imports_exports(&image),
            Err(InspectionError::InvalidValue("ordinal import thunk"))
        );
    }

    #[test]
    fn rejects_invalid_export_ordinals_and_directory_ranges() {
        let mut data = pe_with_exports();
        put_u16(&mut data, 0x334, 2);
        let image = map_image(&data).expect("fixture mapeada");
        assert_eq!(
            inspect_imports_exports(&image),
            Err(InspectionError::InvalidOrdinalIndex(2))
        );

        let mut data = pe_with_exports();
        put_u32(&mut data, OPTIONAL + PE32_PLUS_MIN_SIZE, 0x1ff0);
        put_u32(&mut data, OPTIONAL + PE32_PLUS_MIN_SIZE + 4, 40);
        let image = map_image(&data).expect("fixture mapeada");
        assert_eq!(
            inspect_imports_exports(&image),
            Err(InspectionError::DirectoryOutOfBounds("exports"))
        );
    }

    #[test]
    fn rejects_non_terminated_strings_at_image_boundary() {
        let mut image = map_image(&pe_with_imports()).expect("fixture mapeada");
        put_u32(&mut image.bytes, 0x110c, 0x1ff0);
        image.bytes[0x1ff0..0x2000].fill(b'A');
        assert_eq!(
            inspect_imports_exports(&image),
            Err(InspectionError::UnterminatedString(0x1ff0))
        );
    }

    #[test]
    fn rejects_invalid_load_bases_and_relocation_value_overflow() {
        let data = pe_with_relocations(&[0xA080, 0x0000]);
        let mut image = map_image(&data).expect("fixture mapeada");
        let new_base = image.load_base + 1;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::InvalidLoadBase(new_base))
        );

        let mut data = pe_with_relocations(&[0xA080, 0x0000]);
        put_u64(&mut data, RELOCATION_TARGET_RAW_OFFSET, u64::MAX - 0x7fff);
        let mut image = map_image(&data).expect("fixture mapeada");
        let new_base = image.load_base + 0x10000;
        assert_eq!(
            apply_relocations(&mut image, new_base),
            Err(RelocationError::ValueOverflow(RELOCATION_TARGET_RVA))
        );
    }

    #[test]
    fn rejects_excessive_section_count() {
        let mut data = valid_pe();
        put_u16(&mut data, COFF + 2, MAX_SECTIONS + 1);
        assert_eq!(
            parse_headers(&data),
            Err(ParseError::TooManySections(MAX_SECTIONS + 1))
        );
    }
}
