
use alloc::format;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};

use zune_core::log::trace;

use crate::hevc_decoder::cabac::NUM_CABAC_CONTEXTS;
use crate::hevc_decoder::nal_parser::{NalError, NalFraming, NalParser, NalUnitType};
use crate::hevc_decoder::nal_unit_headers::{Pps, Sps, Vps};
use crate::hevc_decoder::nal_unit_parsers::{decode_pps, decode_sps, decode_vps};
use crate::hevc_decoder::neighbor_tracker::BlockMap;
use crate::hevc_decoder::quadtree::decode_slice;
pub(crate) use crate::hevc_decoder::raw_frame::RawFrame;
use crate::processor::HevcSample;

//pub(crate) static DEBUG_MORE: AtomicBool = AtomicBool::new(false);
pub(crate) const DEBUG_MORE: bool = false;
mod bitstream;
mod cabac;
mod cabac_tables;
mod constants;
pub(crate) mod ctx;
mod deblocker;
mod idct;
pub(crate) mod macros;
pub(crate) mod nal_parser;
pub(crate) mod nal_unit_headers;
mod nal_unit_parsers;
mod neighbor_tracker;
mod quadtree;
mod raw_frame;
mod band;
mod utils;

pub struct HevcDecoder {
    vps_storage: Vec<Option<Vps>>,
    sps_storage: Vec<Option<Sps>>,
    pps_storage: Vec<Option<Pps>>,
    width: usize,
    height: usize,
    pps_id: usize,
    sps_id: usize,
    pub(crate) neighbor_tracker: Option<BlockMap>,
    pub(crate) dependent_slice_contexts: Option<[u8; NUM_CABAC_CONTEXTS]>,
    /// Maximum number of threads used to decode CTU rows in parallel (WPP)
    pub(crate) max_threads: usize,
    /// Luma samples that may still be decoded, shared by the decoders of an
    /// image's tiles
    samples_left: Arc<AtomicUsize>,
    /// Parameter sets read so far
    parameter_sets: usize
}

/// More parameter sets than any picture needs: a corrupt stream may hold very
/// many, each of them with a table of the size of the picture.
const MAX_PARAMETER_SETS: usize = 256;

impl Default for HevcDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl HevcDecoder {
    #[must_use]
    pub fn new() -> Self {
        Self {
            vps_storage:              vec![None; 16],
            sps_storage:              vec![None; 16],
            pps_storage:              vec![None; 64],
            width:                    0,
            height:                   0,
            pps_id:                   0,
            sps_id:                   0,
            neighbor_tracker:         None,
            dependent_slice_contexts: None,
            max_threads:              1,
            samples_left:             Arc::new(AtomicUsize::new(usize::MAX)),
            parameter_sets:           0
        }
    }

    /// Take the luma samples of every picture decoded from `left`, and refuse
    /// pictures larger than what is left: a few corrupt bytes can ask for
    /// gigabytes, or for hours of decoding. Unlimited by default.
    pub fn set_samples_left(&mut self, left: Arc<AtomicUsize>) {
        self.samples_left = left;
    }

    /// Take the samples of a picture from what may still be decoded.
    #[allow(deprecated)] // its new name, try_update, needs a newer compiler
    pub(crate) fn take_samples(&self, sps: &Sps) -> Result<(), NalError> {
        let samples = sps.samples();
        self.samples_left
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| left.checked_sub(samples))
            .map(|_| ())
            .map_err(|left| Self::too_large(samples, left))
    }

    fn too_large(samples: usize, left: usize) -> NalError {
        NalError::Generic(format!("A picture of {samples} samples, more than the {left} allowed"))
    }

    fn count_parameter_set(&mut self) -> Result<(), NalError> {
        self.parameter_sets += 1;
        if self.parameter_sets > MAX_PARAMETER_SETS {
            return Err(NalError::GenericStr("Too many parameter sets"));
        }
        Ok(())
    }

    /// Keep `sps` under its id. Picture parameter sets were checked against
    /// the set they were read with, so they do not outlive a changed one.
    fn store_sps(&mut self, sps: Sps) -> Result<(), NalError> {
        let left = self.samples_left.load(Ordering::Relaxed);
        if sps.samples() > left {
            return Err(Self::too_large(sps.samples(), left));
        }
        let sps_id = sps.sps_id as usize;
        self.width = sps.pic_width_in_luma_samples as usize;
        self.height = sps.pic_height_in_luma_samples as usize;
        if self.sps_storage[sps_id].as_ref().is_some_and(|old| *old != sps) {
            for pps in &mut self.pps_storage {
                if pps.as_ref().is_some_and(|pps| usize::from(pps.sps_id) == sps_id) {
                    *pps = None;
                }
            }
        }
        self.sps_storage[sps_id] = Some(sps);
        Ok(())
    }

    /// Set the maximum number of threads used to decode the CTU rows of a
    /// picture in parallel. Only streams coded with wavefront parallel
    /// processing (`entropy_coding_sync_enabled_flag`) can use more than one.
    /// Defaults to 1.
    pub fn set_max_threads(&mut self, threads: usize) {
        self.max_threads = threads.max(1);
    }

    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }
    #[must_use]
    pub fn height(&self) -> usize {
        self.height
    }

    /// Conformance window of the most recently parsed sequence parameter set,
    /// in luma samples: `(left, right, top, bottom)`.
    #[cfg(feature = "dump-tiles")]
    pub(crate) fn conformance_window(&self) -> (usize, usize, usize, usize) {
        let Some(sps) = self.sps_storage.get(self.sps_id).and_then(Option::as_ref) else {
            return (0, 0, 0, 0);
        };
        let (sx, sy) = sps.chroma_format.get_subsampling();
        let luma = |offset: u64, sub: usize| offset as usize * sub;
        (
            luma(sps.conf_win_left_offset, sx),
            luma(sps.conf_win_right_offset, sx),
            luma(sps.conf_win_top_offset, sy),
            luma(sps.conf_win_bottom_offset, sy)
        )
    }

    /// VUI of the most recently parsed sequence parameter set, if it has one
    pub(crate) fn vui(&self) -> Option<&nal_unit_headers::Vui> {
        self.sps_storage.get(self.sps_id)?.as_ref()?.vui.as_ref()
    }

    pub fn decode(&mut self, sample: &HevcSample) -> Result<Option<RawFrame>, NalError> {
        let nal_parser = NalParser::new_detect(&sample.extents);

        let mut raw_frame = None;
        nal_parser.for_each_nal(|nal| {
            match nal.nal_type {
                // --- Metadata NALs ---
                NalUnitType::VpsNut => {
                    self.count_parameter_set()?;
                    let vps = decode_vps(&nal)?;
                    let vps_id = vps.vps_id as usize;
                    self.vps_storage[vps_id] = Some(vps);
                }
                NalUnitType::SpsNut => {
                    self.count_parameter_set()?;
                    let sps = decode_sps(&nal)?;
                    self.sps_id = sps.sps_id as usize;
                    self.store_sps(sps)?;
                }
                NalUnitType::PpsNut => {
                    self.count_parameter_set()?;
                    let pps = decode_pps(&nal, &self.sps_storage)?;
                    let pps_id = pps.pps_id as usize;
                    self.pps_id = pps.pps_id as usize;
                    self.pps_storage[pps_id] = Some(pps);
                }

                // --- Video Coding Layer (VCL) NALs (The actual frames) ---
                // HEVC VCL NAL types are 0 to 31. We can catch all of them here.
                nal_type if (nal_type as u8) <= 31 => {
                    // Neither the prediction across slices nor the filters,
                    // which run on the whole picture after its slice, are made
                    // for more than one: such pictures came out wrong.
                    if raw_frame.is_some() {
                        return Err(NalError::GenericStr(
                            "Pictures of several slices are not supported"
                        ));
                    }
                    raw_frame = Some(decode_slice(&nal, self)?);
                }

                _ => {
                    trace!("Skipping NAL section {:?}", nal.nal_type);
                }
            }

            Ok(true)
        })?;


        Ok(raw_frame)
    }

    /// Call this if the container format (like HEIC or MP4) provides global
    /// parameter sets in its header (e.g., the `hvcC` box) before video samples.
    pub fn parse_extradata(
        &mut self, extradata: &[u8], nal_framing: NalFraming
    ) -> Result<(), NalError> {
        let binding = [extradata];

        let nal_parser = NalParser::new(&binding, nal_framing);

        nal_parser.for_each_nal(|nal| {
            match nal.nal_type {
                NalUnitType::VpsNut => {
                    self.count_parameter_set()?;
                    let vps = decode_vps(&nal)?;
                    let vps_id = vps.vps_id as usize;
                    self.vps_storage[vps_id] = Some(vps);
                }
                NalUnitType::SpsNut => {
                    self.count_parameter_set()?;
                    self.store_sps(decode_sps(&nal)?)?;
                }
                NalUnitType::PpsNut => {
                    self.count_parameter_set()?;
                    let pps = decode_pps(&nal, &self.sps_storage)?;
                    let pps_id = pps.pps_id as usize;
                    self.pps_storage[pps_id] = Some(pps);
                }
                _ => {
                    trace!("Ignoring non-metadata NAL in extradata: {:?}", nal.nal_type);
                }
            }
            Ok(true)
        })?;

        Ok(())
    }
}

// #[cfg(test)]
// mod tests {
//     use std::fs::read;
//
//     use crate::hevc_decoder::HevcDecoder;
//     use crate::processor::HevcSample;
//
//     #[test]
//     fn tests_load_hvec() {
//         let data = read("/Users/etemesi/rust/zune-image/output_dirs/item_0021.hvc").unwrap();
//
//         let sample = HevcSample {
//             item_id: 0,
//             vps:     None,
//             sps:     None,
//             pps:     None,
//             extents: vec![&data]
//         };
//         let mut decoder = HevcDecoder::new();
//
//         let frame = decoder.decode(sample).unwrap();
//
//         frame.unwrap().dump_ppm("item_0021.ppm").unwrap();
//     }
// }
