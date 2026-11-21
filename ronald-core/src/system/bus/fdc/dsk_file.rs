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
                        for sector in 0..num_sectors {
                            let sector_info_start = 8 * sector as usize + track_start + 0x18;
                            let sector_data_start = (0x80 << sector_size) as usize
                                * sector as usize
                                + track_start
                                + 0x100;

                            log::trace!(
                                "track {}, sector {} (id = {})",
                                contents.at(sector_info_start)?,
                                sector,
                                contents.at(sector_info_start + 0x02)?
                            );

                            let actual_length = if extended {
                                Some(u16::from_le_bytes(
                                    contents.range(0x32, 0x34)?.try_into().unwrap(),
                                ))
                            } else {
                                None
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
                                    .range(
                                        sector_data_start,
                                        sector_data_start + (0x80 << sector_size) as usize,
                                    )?
                                    .to_vec(),
                            );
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
        };

        Ok(disk)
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
                creator: "Ronald".into(),
                num_tracks: self.tracks.len() as u8,
                num_sides: 1,
                track_size: 0,
                tracks: self.tracks,
            }
        }
    }
}
