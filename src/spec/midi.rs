/// MIDI's channel count.
pub(crate) const CHANNELS: usize = 16;

/// What a patch plays from MIDI: the port to open, and the instrument each
/// channel plays.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Midi {
    pub(crate) port: Port,
    /// By channel from 0; an instrument index, or `None` for a channel that
    /// plays nothing.
    pub(crate) channels: [Option<usize>; CHANNELS],
}

/// Which MIDI input port to open.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Port {
    /// the first controller port
    Auto,
    /// the first port whose name holds this
    Named(String),
}
