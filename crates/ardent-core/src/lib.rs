//! Ardent's unified document model: the outline tree that every source format maps onto.

pub mod actions;
pub mod commands;
pub mod config;
pub mod highlight;
pub mod layout;
pub mod outline;
#[cfg(test)]
mod project_list_tests;
pub mod project_tags;
pub mod properties;
#[cfg(test)]
mod property_ownership_tests;
pub mod source;
pub mod structure;
pub mod tags;
pub mod theme;
pub mod view;
pub mod yaml;
