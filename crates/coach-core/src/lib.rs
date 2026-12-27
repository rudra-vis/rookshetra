//! Rookshetra's core: domain types, config, errors and the five port traits.
//!
//! This crate does no I/O: no network, files, processes or clocks. Adapters
//! (in `coach-adapters`) implement the traits; the shells (CLI, desktop)
//! wire them together.
//!
//! `uci` parses a chess engine's UCI output into evals and lines (pure text, no process);
//! `pgn` turns PGN text into parsed games (shakmaty replays every move);
//! `puzzles`, `openings` and `review` turn mistakes into puzzles, name openings and schedule
//! reviews with SM-2;
//! `winchance` holds the Lichess win-chance formula and move labels; `grades` turns labels and
//! engine lines into the ten move grades and the accuracy scores.

pub mod analysis;
pub mod assist;
pub mod bait;
pub mod because;
pub mod book;
pub mod book_eval;
pub mod cards;
pub mod clock;
pub mod compare;
pub mod config;
pub mod control;
pub mod dates;
pub mod details;
pub mod endgame_plan;
pub mod endgames;
pub mod error;
pub mod explain;
pub mod goal;
pub mod grades;
pub mod history;
pub mod human;
pub mod human2;
pub mod labels;
pub mod learn;
pub mod levels;
pub mod material;
pub mod model;
pub mod moments;
pub mod move_says;
pub mod movefacts;
pub mod movemap;
pub mod opening_drills;
pub mod opening_ideas;
pub mod opening_pages;
pub mod openings;
pub mod openings_count;
pub mod openings_played;
pub mod outside;
pub mod pgn;
pub mod plain;
pub mod play;
pub mod ports;
pub mod profile;
pub mod progress;
pub mod progress_chart;
pub mod puzzles;
pub mod queue;
pub mod report;
pub mod review;
pub mod route;
pub mod search;
pub mod show;
pub mod stuck;
pub mod study;
pub mod sync;
pub mod themes;
pub mod today;
pub mod tree;
pub mod uci;
pub mod variants;
pub mod why;
pub mod winchance;

// compiled only with the "testing" feature, so release builds never carry fakes
#[cfg(feature = "testing")]
pub mod fakes;
#[cfg(feature = "testing")]
pub mod testing;
