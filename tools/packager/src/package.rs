use std::fs;
use std::io::{self, Cursor, Write};
use std::path::Path;

use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipArchive, ZipWriter};

use crate::{BINARY, Result};

pub fn write(dist: &Path, archive: &str, payload: &[(&str, Vec<u8>)]) -> Result<String> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in payload {
        let mode = if name.ends_with(".sh") || *name == BINARY {
            0o755
        } else {
            0o644
        };
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .last_modified_time(DateTime::default())
            .system(System::Unix)
            .unix_permissions(mode);
        writer.start_file(*name, options)?;
        writer.write_all(data)?;
    }
    let bytes = writer.finish()?.into_inner();
    let mut package = ZipArchive::new(Cursor::new(&bytes))?;
    if package.len() != payload.len() {
        return Err("Invalid ZIP entry count".into());
    }
    for (index, (name, _)) in payload.iter().enumerate() {
        let mut entry = package.by_index(index)?;
        let actual_name = entry.name()?;
        if actual_name != *name {
            return Err(format!("Expected ZIP entry {name}, found {actual_name}").into());
        }
        io::copy(&mut entry, &mut io::sink())?; // Reading to EOF checks the entry CRC.
    }

    let digest = format!("{:x}", Sha256::digest(&bytes));
    fs::create_dir_all(dist)?;
    fs::write(dist.join(archive), bytes)?;
    fs::write(
        dist.join(format!("{archive}.sha256")),
        format!("{digest}  {archive}\n"),
    )?;
    Ok(digest)
}

pub fn check_elf(data: &[u8]) -> Result<()> {
    const HEADER_SIZE: usize = 64;
    const PROGRAM_HEADER_SIZE: usize = 56;
    const PT_INTERP: [u8; 4] = 3u32.to_le_bytes();

    let header = data.get(..HEADER_SIZE).ok_or("Expected an ELF64 header")?;
    if header[..6] != *b"\x7fELF\x02\x01" || header[18..20] != [0xb7, 0] {
        return Err("Expected a little-endian ARM64 executable".into());
    }
    let offset = usize::try_from(u64::from_le_bytes(header[32..40].try_into()?))?;
    let size = usize::from(u16::from_le_bytes(header[54..56].try_into()?));
    let count = usize::from(u16::from_le_bytes(header[56..58].try_into()?));
    if offset < HEADER_SIZE || size != PROGRAM_HEADER_SIZE || count == 0 {
        return Err("Invalid ELF program header table".into());
    }
    let table = data
        .get(offset..)
        .and_then(|tail| tail.get(..size * count))
        .ok_or("Truncated ELF program header table")?;
    if table
        .chunks_exact(size)
        .any(|header| header[..4] == PT_INTERP)
    {
        return Err("Expected a standalone executable without an ELF interpreter".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::{MATERIAL_SYMBOLS, MODULE_FILES};

    #[test]
    fn writes_a_deterministic_module_zip_with_unix_modes_and_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let archive = "k60e_hotspot_saver-1.1.0-f50f762.zip";
        let payload: Vec<_> = MODULE_FILES
            .into_iter()
            .chain([MATERIAL_SYMBOLS, BINARY])
            .map(|name| (name, name.as_bytes().to_vec()))
            .collect();
        let digest = write(dir.path(), archive, &payload).unwrap();
        let zip_path = dir.path().join(archive);
        let bytes = fs::read(&zip_path).unwrap();
        assert_eq!(digest, format!("{:x}", Sha256::digest(&bytes)));
        assert_eq!(
            fs::read_to_string(dir.path().join(format!("{archive}.sha256"))).unwrap(),
            format!("{digest}  {archive}\n")
        );
        let mut package = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        assert_eq!(package.len(), payload.len());
        for (index, (name, expected)) in payload.iter().enumerate() {
            let mut entry = package.by_index(index).unwrap();
            assert_eq!(entry.name().unwrap(), *name);
            let mode = match *name {
                "customize.sh" | "boot-completed.sh" | "action.sh" | "hotspot.sh"
                | "service.sh" | "uninstall.sh" | BINARY => 0o100755,
                _ => 0o100644,
            };
            assert_eq!(entry.unix_mode(), Some(mode));
            assert_eq!(entry.last_modified(), Some(DateTime::default()));
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            assert_eq!(&data, expected);
        }
        assert_eq!(write(dir.path(), archive, &payload).unwrap(), digest);
        assert_eq!(fs::read(zip_path).unwrap(), bytes);
    }

    #[test]
    fn rejects_wrong_architecture_truncation_and_dynamic_interpreters() {
        let mut elf = [0; 64 + 2 * 56];
        elf[..6].copy_from_slice(b"\x7fELF\x02\x01");
        elf[18] = 0xb7;
        elf[32] = 64;
        elf[54] = 56;
        elf[56] = 2;
        elf[64] = 1;
        assert!(check_elf(&elf).is_ok());
        assert!(check_elf(&elf[..elf.len() - 1]).is_err());
        elf[64 + 56] = 3;
        assert!(
            check_elf(&elf)
                .unwrap_err()
                .to_string()
                .contains("interpreter")
        );
        elf[18] = 0x3e;
        assert!(check_elf(&elf).unwrap_err().to_string().contains("ARM64"));
    }
}
