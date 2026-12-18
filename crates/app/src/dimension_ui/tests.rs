use crate::App;
use crate::dimension;
use crate::scene::Scene;
use crate::scene::tests::shop;
use crate::session::Session;
use crate::test_support::*;
use crate::top_bar_ui::TOP_TEXT_BOXES;
use archviz_core::Action;
use archviz_core::Length;
use archviz_core::Source;
use archviz_core::Uuid;
use eframe::egui;
use eframe::egui::Pos2;
use eframe::egui::Shape;

mod conflicts;
mod highlights;
