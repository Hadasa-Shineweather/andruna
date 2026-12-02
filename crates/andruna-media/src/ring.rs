//! A byte ring of whole frames between a stream's guest side and its
//! render or capture thread (always used under the stream's lock).

pub struct Ring {
    buf: Vec<u8>,
    frame: usize,
    head: usize,
    len: usize,
}

impl Ring {
    /// A ring of `frames` frames of `frame` bytes.
    pub fn new(frames: usize, frame: usize) -> Ring {
        Ring {
            buf: vec![0; frames.max(1) * frame],
            frame,
            head: 0,
            len: 0,
        }
    }

    pub fn frame_bytes(&self) -> usize {
        self.frame
    }

    pub fn capacity(&self) -> usize {
        self.buf.len() / self.frame
    }

    /// Frames held.
    pub fn frames(&self) -> usize {
        self.len / self.frame
    }

    /// Appends up to `src.len() / frame` frames, as many as fit; returns
    /// the frames appended.
    pub fn push(&mut self, src: &[u8]) -> usize {
        let n = (src.len() / self.frame).min(self.capacity() - self.frames());
        let bytes = n * self.frame;
        let cap = self.buf.len();
        let tail = (self.head + self.len) % cap;
        let first = bytes.min(cap - tail);
        self.buf[tail..tail + first].copy_from_slice(&src[..first]);
        self.buf[..bytes - first].copy_from_slice(&src[first..bytes]);
        self.len += bytes;
        n
    }

    /// The oldest `frames` frames (at most those held) as up to two
    /// slices, without removing them.
    pub fn peek(&self, frames: usize) -> (&[u8], &[u8]) {
        let bytes = frames.min(self.frames()) * self.frame;
        let cap = self.buf.len();
        let first = bytes.min(cap - self.head);
        (
            &self.buf[self.head..self.head + first],
            &self.buf[..bytes - first],
        )
    }

    /// Removes the oldest `frames` frames (at most those held).
    pub fn consume(&mut self, frames: usize) {
        let bytes = frames.min(self.frames()) * self.frame;
        self.head = (self.head + bytes) % self.buf.len();
        self.len -= bytes;
    }

    /// Moves up to `dst.len() / frame` frames out; returns the frames moved.
    pub fn pop(&mut self, dst: &mut [u8]) -> usize {
        let n = (dst.len() / self.frame).min(self.frames());
        let (a, b) = self.peek(n);
        dst[..a.len()].copy_from_slice(a);
        dst[a.len()..a.len() + b.len()].copy_from_slice(b);
        self.consume(n);
        n
    }

    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_around() {
        let mut r = Ring::new(4, 2);
        assert_eq!(r.push(&[1, 1, 2, 2, 3, 3]), 3);
        let mut o = [0u8; 4];
        assert_eq!(r.pop(&mut o), 2);
        assert_eq!(o, [1, 1, 2, 2]);
        assert_eq!(r.push(&[4, 4, 5, 5, 6, 6, 7, 7]), 3);
        assert_eq!(r.frames(), 4);
        let mut o = [0u8; 8];
        assert_eq!(r.pop(&mut o), 4);
        assert_eq!(o, [3, 3, 4, 4, 5, 5, 6, 6]);
        assert_eq!(r.frames(), 0);
    }
}
