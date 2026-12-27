//! An OpenGL ES 2.0 renderer for Rune, for devices without Vulkan.
//!
//! Old GPUs (the Mali-450 in a 2016 Fire TV Stick is what this was written for) have little
//! precision and speed in their fragment shaders, and no more than ES 2.0. So the CPU cuts every
//! shape into quads whose pixels all need the same simple work: the flat inside of a box is a plain
//! fill, and only its corners run the shader that works out a curve. Shapes that need a costly
//! shader (shadows, vector paths, gradients at an angle) are painted by Rune's own CPU painter
//! once and drawn as pictures from then on.
//!
//! [`install`] makes Rune's Android host use it where it would otherwise draw with the CPU.

mod clip;
pub mod egl;
pub mod gl;
mod mesh;
mod presenter;
mod render;
mod shaders;
mod sprites;
mod textures;

pub use presenter::install;
pub use render::{Frame, Renderer, Unsupported};
