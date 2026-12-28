// Módulos del backend de topwx.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

pub mod calidad;
pub mod cleanup;
pub mod cli;
pub mod company;
pub mod config;
pub mod console;
pub mod dateutil;
pub mod db;
pub mod desviacion;
pub mod errs;
pub mod etf;
pub mod evaluator;
pub mod etfq;
pub mod jsonnum;
pub mod history;
pub mod jsonio;
pub mod logx;
pub mod market;
pub mod momentum;
pub mod model;
pub mod numfmt;
pub mod panel;
pub mod pipeline;
pub mod pricecache;
pub mod quant;
pub mod repo;
pub mod sector;
pub mod report;
pub mod stats;
pub mod site;
pub mod visor;
pub mod web;
pub mod xlsx;
pub mod yahoo;

#[cfg(test)]
pub(crate) mod testutil;
