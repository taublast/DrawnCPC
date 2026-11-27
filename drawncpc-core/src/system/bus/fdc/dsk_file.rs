use std::{convert::TryInto, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::system::bus::fdc::Chrn;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Disk {
    pub path: PathBuf,
    pub extended: bool,
    pub creator: String,
    pub num_tracks: u8,
    pub num_sides: u8,
    pub track_size: u16,
    pub tracks: Vec<Track>,
    /// A sector was written or a track formatted since the last `to_bytes`.
    #[serde(default)]
    pub modified: bool,
}

/// The bytes of a DSK file; every read checks the length, so a short or damaged file is
/// refused with an error instead of a panic.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn at(&self, index: usize) -> std::io::Result<u8> {
        self.0.get(index).copied().ok_or_else(truncated)
    }

    fn range(&self, start: usize, end: usize) -> std::io::Result<&[u8]> {
        self.0.get(start..end).ok_or_else(truncated)
    }
}

fn truncated() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::UnexpectedEof,
        "The disk image is shorter than its headers say.",
    )
}

impl Disk {
    pub fn load(rom: Vec<u8>, path: PathBuf) -> std::io::Result<Disk> {
        // TODO: use custom Result instead of std::io:Result
        log::debug!("Loading DSK file.");

        let contents = Bytes(&rom);

        let standard_header = b"MV - CPCEMU Disk-File\r\nDisk-Info\r\n";
        let extended_header = b"EXTENDED CPC DSK File\r\nDisk-Info\r\n";
        let extended = if contents.range(0, 0x08)? == &standard_header[0..0x8] {
            // some disk images have a slightly different header. so don't compare the whole header
            false
        } else if contents.range(0, 0x22)? == &extended_header[0..0x22] {
            true
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Could not find the expected file header.",
            ));
        };

        let creator = String::from_utf8(contents.range(0x22, 0x30)?.to_vec()).unwrap_or_default();

        let num_tracks = contents.at(0x30)?;
        let num_sides = contents.at(0x31)?;
        let track_size = u16::from_le_bytes(contents.range(0x32, 0x34)?.try_into().unwrap());

        let header = b"Track-Info\r\n";
        let mut tracks = Vec::new();
        for track in 0..num_tracks {
            for side in 0..num_sides {
                // An extended image lists a track it does not hold (unformatted) with size 0:
                // it stays in place as a track without sectors.
                let index = num_sides as usize * track as usize + side as usize;
                if extended && contents.at(0x34 + index)? == 0 {
                    tracks.push(Track {
                        track,
                        side,
                        sector_size: 0,
                        num_sectors: 0,
                        gap3_length: 0,
                        filler_byte: 0,
                        sector_infos: Vec::new(),
                        sectors: Vec::new(),
                    });
                    continue;
                }
                let track_start = if extended {
                    let mut offset_sum = 0x100usize;
                    for i in 0..(num_sides as usize * track as usize + side as usize) {
                        offset_sum += (contents.at(0x34 + i)? as usize) << 8;
                    }
                    offset_sum
                } else {
                    track_size as usize * (num_sides as usize * track as usize + side as usize)
                        + 0x100
                };
                // "Track-Info" then CR LF in the format; some images (TOSEC dumps among them)
                // have spaces there: only the name is compared.
                match contents
                    .range(track_start, track_start + 0x0a)?
                    .cmp(&header[..0x0a])
                {
                    std::cmp::Ordering::Equal => {
                        let track = contents.at(track_start + 0x10)?; // TODO: verify this is the same as the shadowed value?
                        let side = contents.at(track_start + 0x11)?; // TODO: verify this is the same as the shadowed value?
                        let sector_size = contents.at(track_start + 0x14)?;
                        // N above 7 would be more than 16 KB a sector: no real disk has it.
                        if sector_size > 7 {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "A sector size in the disk image is out of range.",
                            ));
                        }
                        let num_sectors = contents.at(track_start + 0x15)?;
                        let gap3_length = contents.at(track_start + 0x16)?;
                        let filler_byte = contents.at(track_start + 0x15)?;

                        let mut sector_infos = Vec::new();
                        let mut sectors = Vec::new();
                        // The sectors' data follow the track header one after the other.
                        let mut sector_data_start = track_start + 0x100;
                        for sector in 0..num_sectors {
                            let sector_info_start = 8 * sector as usize + track_start + 0x18;

                            log::trace!(
                                "track {}, sector {} (id = {})",
                                contents.at(sector_info_start)?,
                                sector,
                                contents.at(sector_info_start + 0x02)?
                            );

                            // An extended image gives each sector's stored length in its entry (copy
                            // protections use sectors shorter or longer than their size code).
                            let actual_length = if extended {
                                Some(u16::from_le_bytes(
                                    contents
                                        .range(sector_info_start + 0x06, sector_info_start + 0x08)?
                                        .try_into()
                                        .unwrap(),
                                ))
                            } else {
                                None
                            };
                            let data_length = match actual_length {
                                Some(length) if length > 0 => length as usize,
                                _ => (0x80 << sector_size) as usize,
                            };

                            sector_infos.push(SectorInfo {
                                chrn: Chrn {
                                    cylinder_number: contents.at(sector_info_start)?,
                                    head_address: contents.at(sector_info_start + 0x01)?,
                                    record: contents.at(sector_info_start + 0x02)?,
                                    number: contents.at(sector_info_start + 0x03)?,
                                },
                                fdc_status1: contents.at(sector_info_start + 0x04)?,
                                fdc_status2: contents.at(sector_info_start + 0x05)?,
                                actual_length,
                            });

                            sectors.push(
                                contents
                                    .range(sector_data_start, sector_data_start + data_length)?
                                    .to_vec(),
                            );
                            sector_data_start += data_length;
                        }

                        tracks.push(Track {
                            track,
                            side,
                            sector_size,
                            num_sectors,
                            gap3_length,
                            filler_byte,
                            sector_infos,
                            sectors,
                        });
                    }
                    _ => {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "Could not find the expected track header.",
                        ));
                    }
                }
            }
        }

        let disk = Disk {
            path,
            extended,
            creator,
            num_tracks,
            num_sides,
            track_size,
            tracks,
            modified: false,
        };

        Ok(disk)
    }

    /// The disk as an extended DSK image (each track and sector with its own size), as `load`
    /// reads it back.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut blocks: Vec<Vec<u8>> = Vec::new();
        for track in &self.tracks {
            if track.sector_infos.is_empty() {
                // Unformatted: no block, size 0 in the table.
                blocks.push(Vec::new());
                continue;
            }
            let header_len = (0x18 + 8 * track.sector_infos.len()).div_ceil(0x100) * 0x100;
            let mut block = b"Track-Info\r\n".to_vec();
            block.resize(header_len, 0);
            block[0x10] = track.track;
            block[0x11] = track.side;
            block[0x14] = track.sector_size;
            block[0x15] = track.sector_infos.len() as u8;
            block[0x16] = track.gap3_length;
            block[0x17] = track.filler_byte;
            for (i, (info, data)) in track.sector_infos.iter().zip(&track.sectors).enumerate() {
                let at = 0x18 + 8 * i;
                let length = data.len() as u16;
                block[at..at + 8].copy_from_slice(&[
                    info.chrn.cylinder_number,
                    info.chrn.head_address,
                    info.chrn.record,
                    info.chrn.number,
                    info.fdc_status1,
                    info.fdc_status2,
                    length as u8,
                    (length >> 8) as u8,
                ]);
            }
            for data in &track.sectors {
                block.extend_from_slice(data);
            }
            block.resize(block.len().div_ceil(0x100) * 0x100, 0);
            blocks.push(block);
        }
        let mut image = b"EXTENDED CPC DSK File\r\nDisk-Info\r\n".to_vec();
        image.extend_from_slice(b"DrawnCPC      ");
        image.resize(0x100, 0);
        let sides = self.num_sides.max(1);
        image[0x30] = (self.tracks.len() / sides as usize) as u8;
        image[0x31] = sides;
        for (i, block) in blocks.iter().enumerate() {
            image[0x34 + i] = (block.len() / 0x100) as u8;
        }
        for block in blocks {
            image.extend_from_slice(&block);
        }
        image
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub track: u8,
    pub side: u8,
    pub sector_size: u8,
    pub num_sectors: u8,
    pub gap3_length: u8,
    pub filler_byte: u8,
    pub sector_infos: Vec<SectorInfo>,
    pub sectors: Vec<Vec<u8>>,
}

impl Track {
    pub fn find_sector(&self, chrn: Chrn, match_cylinder: bool) -> Option<usize> {
        self.sector_infos.iter().position(|sector_info| {
            log::debug!(
                "Comparing sector CHRN: {} with requested CHRN: {} (match_cylinder={})",
                sector_info.chrn,
                chrn,
                match_cylinder,
            );
            (!match_cylinder || sector_info.chrn.cylinder_number == chrn.cylinder_number)
                && sector_info.chrn.head_address == chrn.head_address
                && sector_info.chrn.record == chrn.record
                && sector_info.chrn.number == chrn.number
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectorInfo {
    pub chrn: Chrn,
    pub fdc_status1: u8, // TODO: do we actually use this?
    pub fdc_status2: u8, // TODO: do we actually use this?
    pub actual_length: Option<u16>,
}

#[cfg(test)]
pub use tests::DiskBuilder;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_images_keep_each_sectors_own_length() {
        let mut image = b"EXTENDED CPC DSK File\r\nDisk-Info\r\n".to_vec();
        image.resize(0x100, 0);
        image[0x30] = 1; // tracks
        image[0x31] = 1; // sides
        image[0x34] = 0x04; // track 0: 0x400 bytes (header + 0x200 + 0x100)
        let mut track = b"Track-Info\r\n".to_vec();
        track.resize(0x100, 0);
        track[0x14] = 2; // size code: 512 bytes
        track[0x15] = 2; // sectors
        // Sector C1: 512 bytes stored; sector C2: size code 6 (8 KB) but 256 bytes stored.
        track[0x18..0x20].copy_from_slice(&[0, 0, 0xc1, 2, 0, 0, 0x00, 0x02]);
        track[0x20..0x28].copy_from_slice(&[0, 0, 0xc2, 6, 0, 0, 0x00, 0x01]);
        image.extend(track);
        image.extend([0x11; 0x200]);
        image.extend([0x22; 0x100]);

        // A second track listed with size 0: not in the image (unformatted).
        image[0x30] = 2;
        let disk = Disk::load(image, PathBuf::from("protected.dsk")).unwrap();
        assert_eq!(disk.tracks.len(), 2);
        assert!(disk.tracks[1].sectors.is_empty());
        let sectors = &disk.tracks[0].sectors;
        assert_eq!((sectors[0].len(), sectors[1].len()), (0x200, 0x100));
        assert!(sectors[1].iter().all(|b| *b == 0x22));
        assert_eq!(disk.tracks[0].sector_infos[1].actual_length, Some(0x100));
    }

    #[test]
    fn a_short_or_damaged_image_is_refused_not_a_panic() {
        let path = PathBuf::from("broken.dsk");
        assert!(Disk::load(b"not a real disk".to_vec(), path.clone()).is_err());
        assert!(Disk::load(Vec::new(), path.clone()).is_err());
        // A real header that promises tracks the file does not hold.
        let mut header = b"MV - CPCEMU Disk-File\r\nDisk-Info\r\n".to_vec();
        header.resize(0x100, 0);
        header[0x30] = 40;
        header[0x31] = 1;
        header[0x32..0x34].copy_from_slice(&0x1300u16.to_le_bytes());
        assert!(Disk::load(header, path).is_err());
    }

    pub struct DiskBuilder {
        current_track: Option<Track>,
        tracks: Vec<Track>,
    }

    impl DiskBuilder {
        pub fn new() -> Self {
            Self {
                current_track: None,
                tracks: Vec::new(),
            }
        }

        pub fn add_track(mut self, track: u8) -> Self {
            if let Some(current_track) = self.current_track.take() {
                self.tracks.push(current_track);
            }

            self.current_track = Some(Track {
                track,
                side: 0,
                sector_size: 0,
                num_sectors: 0,
                gap3_length: 0,
                filler_byte: 0,
                sector_infos: Vec::new(),
                sectors: Vec::new(),
            });

            self
        }

        pub fn with_sector(
            mut self,
            chrn: Chrn,
            data: Vec<u8>,
            fdc_status1: u8,
            fdc_status2: u8,
        ) -> Self {
            let current_track = self
                .current_track
                .as_mut()
                .expect("track needed before adding a sector");
            current_track.sector_infos.push(SectorInfo {
                chrn,
                fdc_status1,
                fdc_status2,
                actual_length: None,
            });
            current_track.sectors.push(data);
            self
        }

        pub fn build(mut self) -> Disk {
            if let Some(current_track) = self.current_track.take() {
                self.tracks.push(current_track);
            }

            Disk {
                path: "test".into(),
                extended: false,
                creator: "DrawnCPC".into(),
                num_tracks: self.tracks.len() as u8,
                num_sides: 1,
                track_size: 0,
                tracks: self.tracks,
                modified: false,
            }
        }
    }
}
