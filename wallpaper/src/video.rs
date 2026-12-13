use std::cell::Cell;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;

use gstreamer as gst;
use solanum_common::log;
use solanum_common::look::gtk::{gdk, glib};
use solanum_common::words::t;

use glib::prelude::*;
use gst::prelude::*;

const STILL: u64 = 30;
const DECODERS: [&str; 7] = [
    "vah264dec",
    "vah265dec",
    "vavp8dec",
    "vavp9dec",
    "vaav1dec",
    "vampeg2dec",
    "vajpegdec",
];

fn made(element: &str) -> Result<gst::Element, String> {
    gst::ElementFactory::make(element)
        .build()
        .map_err(|_| t("GStreamer has no %s", &[&element]))
}

fn uri(file: &Path) -> Result<String, String> {
    glib::filename_to_uri(file, None)
        .map(|uri| uri.to_string())
        .map_err(|error| error.to_string())
}

fn playbin(file: &Path) -> Result<gst::Element, String> {
    gst::init().map_err(|error| error.to_string())?;
    let playbin = made("playbin3")?;
    playbin.set_property("uri", uri(file)?);
    playbin.set_property_from_str("flags", "video");
    Ok(playbin)
}

fn through_gpu() {
    let registry = gst::Registry::get();
    for name in DECODERS {
        if let Some(feature) = registry.lookup_feature(name) {
            if feature.rank() < gst::Rank::PRIMARY {
                feature.set_rank(gst::Rank::PRIMARY + 1);
            }
        }
    }
}

pub struct Player {
    playbin: gst::Element,
    pub paintable: gdk::Paintable,
    _watch: gst::bus::BusWatchGuard,
    playing: Cell<bool>,
    rate: Rc<Cell<f64>>,
}

fn again(playbin: &gst::Element, rate: f64, from: gst::ClockTime) {
    let flags = gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT;
    let _ = playbin.seek(
        rate,
        flags,
        gst::SeekType::Set,
        from,
        gst::SeekType::None,
        gst::ClockTime::NONE,
    );
}

impl Player {
    pub fn new(file: &Path, failed: impl Fn(String) + 'static) -> Result<Player, String> {
        let playbin = playbin(file)?;
        through_gpu();
        let sink = made("gtk4paintablesink")?;
        let paintable = sink.property::<gdk::Paintable>("paintable");
        let gl = paintable
            .property::<Option<gdk::GLContext>>("gl-context")
            .is_some();
        let sink = match gl.then(|| made("glsinkbin").ok()).flatten() {
            Some(bin) => {
                bin.set_property("sink", &sink);
                bin
            }
            None => sink,
        };
        playbin.set_property("video-sink", &sink);
        playbin
            .set_state(gst::State::Paused)
            .map_err(|error| error.to_string())?;
        let rate = Rc::new(Cell::new(1.0));
        let looping = rate.clone();
        let weak = playbin.downgrade();
        let bus = playbin
            .bus()
            .ok_or_else(|| t("the video has no bus", &[]))?;
        let watch = bus
            .add_watch_local(move |_, message| {
                match message.view() {
                    gst::MessageView::Eos(_) => {
                        if let Some(playbin) = weak.upgrade() {
                            again(&playbin, looping.get(), gst::ClockTime::ZERO);
                        }
                    }
                    gst::MessageView::Error(error) => failed(error.error().to_string()),
                    _ => {}
                }
                glib::ControlFlow::Continue
            })
            .map_err(|error| error.to_string())?;
        Ok(Player {
            playbin,
            paintable,
            _watch: watch,
            playing: Cell::new(false),
            rate,
        })
    }

    pub fn play(&self, playing: bool, slow: bool) {
        let rate = if slow { 0.5 } else { 1.0 };
        if playing != self.playing.get() {
            let state = if playing {
                gst::State::Playing
            } else {
                gst::State::Paused
            };
            if self.playbin.set_state(state).is_err() {
                log::warn(t("the video can't change from playing to resting", &[]));
            }
            self.playing.set(playing);
        }
        if rate != self.rate.get() {
            let at = self
                .playbin
                .query_position::<gst::ClockTime>()
                .unwrap_or(gst::ClockTime::ZERO);
            again(&self.playbin, rate, at);
            self.rate.set(rate);
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.playbin.set_state(gst::State::Null);
    }
}

fn first_frame(file: &Path, out: &Path) -> Result<(), String> {
    let playbin = playbin(file)?;
    let convert = made("videoconvert")?;
    let encode = made("pngenc")?;
    encode.set_property("snapshot", true);
    let sink = made("filesink")?;
    sink.set_property(
        "location",
        out.to_str()
            .ok_or_else(|| t("the picture's name isn't UTF-8", &[]))?,
    );
    let bin = gst::Bin::new();
    bin.add_many([&convert, &encode, &sink])
        .and_then(|()| gst::Element::link_many([&convert, &encode, &sink]))
        .map_err(|error| error.to_string())?;
    let pad = convert
        .static_pad("sink")
        .ok_or_else(|| t("videoconvert has no sink", &[]))?;
    let ghost = gst::GhostPad::with_target(&pad).map_err(|error| error.to_string())?;
    bin.add_pad(&ghost).map_err(|error| error.to_string())?;
    playbin.set_property("video-sink", &bin);
    let bus = playbin
        .bus()
        .ok_or_else(|| t("the video has no bus", &[]))?;
    playbin
        .set_state(gst::State::Playing)
        .map_err(|error| error.to_string())?;
    let mut outcome = Err(t("no frame came in %d seconds", &[&STILL]));
    for message in bus.iter_timed(gst::ClockTime::from_seconds(STILL)) {
        match message.view() {
            gst::MessageView::Eos(_) => {
                outcome = Ok(());
                break;
            }
            gst::MessageView::Error(error) => {
                outcome = Err(error.error().to_string());
                break;
            }
            _ => {}
        }
    }
    let _ = playbin.set_state(gst::State::Null);
    outcome
}

pub fn still(file: &Path, out: &Path) -> ExitCode {
    match first_frame(file, out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
