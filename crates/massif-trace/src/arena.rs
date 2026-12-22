//! A buffer on the graphics card that holds pieces of different lengths:
//! each put where there is room, sent alone, and given back when it is
//! replaced. Nothing else moves, and no copy is kept here.

use std::collections::BTreeMap;

pub struct Arena {
    label: &'static str,
    pub buffer: wgpu::Buffer,
    /// The free pieces, in words: from where, how many.
    free: BTreeMap<u32, u32>,
    pub used: u64,
    /// Bytes sent since the last time this was looked at.
    pub sent: u64,
}

pub fn storage(device: &wgpu::Device, label: &str, bytes: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: bytes.max(16).next_multiple_of(16), usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false })
}

impl Arena {
    pub fn new(device: &wgpu::Device, label: &'static str, words: u32) -> Self {
        Self { label, buffer: storage(device, label, words as u64 * 4), free: BTreeMap::from([(0, words)]), used: 0, sent: 0 }
    }

    /// Put `words` where they fit: where, or `None` if the card cannot
    /// hold them. True when the buffer was made anew, larger.
    pub fn put(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, words: &[u32], most: u64) -> Option<(u32, bool)> {
        let n = words.len() as u32;
        if n == 0 {
            return Some((0, false));
        }
        let mut grown = false;
        let at = loop {
            if let Some((&at, &room)) = self.free.iter().find(|&(_, &room)| room >= n) {
                self.free.remove(&at);
                if room > n {
                    self.free.insert(at + n, room - n);
                }
                break at;
            }
            if !self.grow(device, queue, n, most) {
                return None;
            }
            grown = true;
        };
        queue.write_buffer(&self.buffer, at as u64 * 4, bytemuck::cast_slice(words));
        self.used += n as u64;
        self.sent += n as u64 * 4;
        Some((at, grown))
    }

    pub fn give_back(&mut self, at: u32, n: u32) {
        if n == 0 {
            return;
        }
        self.used -= n as u64;
        let (mut at, mut n) = (at, n);
        if let Some((&before, &room)) = self.free.range(..at).next_back()
            && before + room == at
        {
            self.free.remove(&before);
            (at, n) = (before, n + room);
        }
        if let Some(room) = self.free.remove(&(at + n)) {
            n += room;
        }
        self.free.insert(at, n);
    }

    fn grow(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, need: u32, most: u64) -> bool {
        let have = self.buffer.size() / 4;
        let want = (have + have / 2).max(have + need as u64).min(most / 4);
        if want < have + need as u64 {
            return false;
        }
        let larger = storage(device, self.label, want * 4);
        let mut enc = device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.buffer, 0, &larger, 0, have * 4);
        queue.submit([enc.finish()]);
        self.buffer = larger;
        let more = (self.buffer.size() / 4 - have) as u32;
        // As if the new end had been taken, then given back.
        self.used += more as u64;
        self.give_back(have as u32, more);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_given_back_join_up() {
        let mut free = BTreeMap::from([(100u32, 28u32)]);
        // The same steps as `give_back`, without a card.
        let give = |free: &mut BTreeMap<u32, u32>, at: u32, n: u32| {
            let (mut at, mut n) = (at, n);
            if let Some((&b, &r)) = free.range(..at).next_back()
                && b + r == at
            {
                free.remove(&b);
                (at, n) = (b, n + r);
            }
            if let Some(r) = free.remove(&(at + n)) {
                n += r;
            }
            free.insert(at, n);
        };
        give(&mut free, 0, 40);
        give(&mut free, 60, 40);
        assert_eq!(free.len(), 2);
        give(&mut free, 40, 20);
        assert_eq!(free, BTreeMap::from([(0, 128)]));
    }
}
