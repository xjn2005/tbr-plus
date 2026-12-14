#[macro_use]
extern crate markup5ever;

use book::BookLoader;
use common::Position;
use container::ContainerManager;

pub mod annotations;
pub mod book;
pub mod color;
pub mod common;
pub mod config;
pub mod container;
pub mod controller;
#[cfg(feature = "gui")]
pub mod font;
pub mod html_parser;
pub mod library;
pub mod list;
pub mod reader;
mod xhtml;
