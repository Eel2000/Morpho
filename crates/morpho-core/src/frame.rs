/// Decides when a frame is drawn. Frames are only produced on request, so an
/// idle app draws nothing.
#[derive(Debug, Default)]
pub struct FrameScheduler {
    requested: bool,
    frames_drawn: u64,
}

impl FrameScheduler {
    /// A new counter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Ask for a frame at the next vsync. Cheap to call repeatedly.
    pub fn request_frame(&mut self) {
        self.requested = true;
    }

    /// Called by the host at vsync. Returns true if a frame must be drawn now.
    pub fn begin_frame(&mut self) -> bool {
        if self.requested {
            self.requested = false;
            self.frames_drawn += 1;
            true
        } else {
            false
        }
    }

    /// How many frames were drawn.
    pub fn frames_drawn(&self) -> u64 {
        self.frames_drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_draws_nothing() {
        let mut s = FrameScheduler::new();
        for _ in 0..100 {
            assert!(!s.begin_frame());
        }
        assert_eq!(s.frames_drawn(), 0);
    }

    #[test]
    fn many_requests_make_one_frame() {
        let mut s = FrameScheduler::new();
        s.request_frame();
        s.request_frame();
        assert!(s.begin_frame());
        assert!(!s.begin_frame());
        assert_eq!(s.frames_drawn(), 1);
    }
}
