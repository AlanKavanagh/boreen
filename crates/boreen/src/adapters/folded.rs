use crate::adapters::{AdapterInput, Capture, CaptureSample, Frame, ProfileAdapter};
use crate::profile_input::parse_folded_profile;
use crate::util::Side;
use anyhow::{Context, Result};

pub struct FoldedAdapter;

impl ProfileAdapter for FoldedAdapter {
    fn id(&self) -> &'static str {
        "folded"
    }

    fn parse(&self, input: &AdapterInput, side: Side) -> Result<Capture> {
        let text = std::str::from_utf8(&input.bytes)
            .with_context(|| format!("{side} profile is not valid UTF-8"))?;
        let stacks = parse_folded_profile(text, side)?;
        Ok(Capture {
            format: "folded",
            samples: stacks
                .into_iter()
                .map(|stack| CaptureSample {
                    frames: stack.frames.into_iter().map(Frame::named).collect(),
                    weight: stack.weight,
                })
                .collect(),
        })
    }
}
