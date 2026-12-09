//! Hex's Dot scope without a GPU: the simulation (`sim`, ported from Hex, github.com/anomalyco/hex, MIT,
//! (c) 2026 Christopher Langton) and a CPU port of its fragment shader (`raster`) that shades BGRA frames.
//! No UI dependencies; the app turns the frames into GPUI images.

pub mod fx;
pub mod raster;
pub mod sim;
mod spring;
