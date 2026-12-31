//! Overlap JPEG entropy decoding with lossless row packing on large opens.
//! Only owned strips cross the thread boundary. The synchronous fallback,
//! the two-slot limit and joining on cancellation keep the lifetime bounded.
use super::{Bitmap, Failure, Goal, Mode, Result, Size, Strips};
use std::{
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread::{Builder, JoinHandle},
};

pub(in crate::jpeg) enum Feed {
    Direct(Strips),
    Running(Pipeline),
}

impl Feed {
    pub(in crate::jpeg) fn new(
        input: Size,
        dst: Size,
        preview: bool,
        goal: Goal,
        source: Size,
    ) -> Result<Self> {
        Ok(Self::Direct(Strips::new(
            input, dst, preview, goal, source,
        )?))
    }

    pub(in crate::jpeg) fn preview(&mut self) -> Result<Bitmap> {
        match self {
            Self::Direct(local) => local.preview(),
            Self::Running(_) => Err(Failure::Invalid),
        }
    }

    pub(in crate::jpeg) fn push(&mut self, y: u32, data: &[u8]) -> bool {
        if y == 0
            && let Self::Direct(local) = self
            && matches!(local.mode, Mode::Grid(_) | Mode::AwaitFinal)
            && local.preserve
            && local.input.pixels() >= 512 * 1024
            && local.input.w <= 4096
            && local.input.h <= 4096
            && let Some((pipe, start)) = Pipeline::start(local.input)
        {
            let Self::Direct(local) = std::mem::replace(self, Self::Running(pipe)) else {
                unreachable!()
            };
            if start.send(local).is_err() {
                return false;
            }
        }
        match self {
            Self::Direct(local) => local.push(y, data),
            Self::Running(pipe) => pipe.push(y, data),
        }
    }

    pub(in crate::jpeg) fn finish(self) -> Result<Bitmap> {
        match self {
            Self::Direct(local) => local.finish(),
            Self::Running(mut pipe) => pipe.join(),
        }
    }
}

pub(in crate::jpeg) struct Pipeline {
    stride: usize,
    chunk: usize,
    height: u32,
    received: u32,
    pending: Vec<u8>,
    free: Receiver<Vec<u8>>,
    tx: Option<SyncSender<Vec<u8>>>,
    worker: Option<JoinHandle<Result<Bitmap>>>,
}

impl Pipeline {
    fn start(input: Size) -> Option<(Self, SyncSender<Strips>)> {
        let stride = input.w as usize * 4;
        // Transfer complete source rows. Neither slot exceeds 64 KiB.
        let chunk = (64 * 1024 / stride).min(16) * stride;
        let (ready, initial) = sync_channel::<Strips>(1);
        let (tx, rx) = sync_channel::<Vec<u8>>(2);
        let (recycle, free) = sync_channel(2);
        for _ in 0..2 {
            let mut bytes = Vec::new();
            bytes.try_reserve_exact(chunk).ok()?;
            recycle.send(bytes).ok()?;
        }
        let worker = Builder::new()
            .name("JPEG rows".into())
            .spawn(move || {
                let mut surface = initial.recv().map_err(|_| Failure::Invalid)?;
                let mut y = 0;
                for mut bytes in rx {
                    if !surface.push(y, &bytes) {
                        return Err(Failure::Invalid);
                    }
                    y += (bytes.len() / stride) as u32;
                    bytes.clear();
                    recycle.send(bytes).map_err(|_| Failure::Cancelled)?;
                }
                if y != input.h {
                    return Err(Failure::Cancelled);
                }
                surface.finish()
            })
            .ok()?;
        let pipe = Self {
            stride,
            chunk,
            height: input.h,
            received: 0,
            pending: Vec::new(),
            free,
            tx: Some(tx),
            worker: Some(worker),
        };
        Some((pipe, ready))
    }

    fn push(&mut self, y: u32, mut data: &[u8]) -> bool {
        if y != self.received
            || !data.len().is_multiple_of(self.stride)
            || data.len() / self.stride > (self.height - y) as usize
        {
            return false;
        }
        while !data.is_empty() {
            if self.pending.capacity() == 0 {
                let Ok(buf) = self.free.recv() else {
                    return false;
                };
                self.pending = buf;
            }
            let take = data.len().min(self.chunk - self.pending.len());
            self.pending.extend_from_slice(&data[..take]);
            data = &data[take..];
            self.received += (take / self.stride) as u32;
            if self.pending.len() == self.chunk || self.received == self.height {
                let buf = std::mem::take(&mut self.pending);
                if self.tx.as_ref().unwrap().send(buf).is_err() {
                    return false;
                }
            }
        }
        true
    }

    fn join(&mut self) -> Result<Bitmap> {
        self.tx.take();
        self.worker
            .take()
            .unwrap()
            .join()
            .map_err(|_| Failure::Invalid)?
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_strips_join_on_cancel_and_reopen() {
        let input = Size::new(1024, 701);
        let target = Size::new(740, 500);
        let open = || Feed::new(input, target, false, Goal::Open(target), input).unwrap();
        let mut probe = open();
        assert!(probe.push(0, &vec![255; 4096 * 4]));
        assert!(matches!(probe, Feed::Running(_)));
        assert!(!probe.push(5, &[255; 4096]));
        drop(probe);

        let mut next = open();
        let mut direct = Strips::new(input, target, false, Goal::Open(target), input).unwrap();
        let mut line = vec![0; 4096];
        for y in 0..input.h {
            for (i, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                pixel.copy_from_slice(&[i as u8, y as u8, i as u8, 255]);
            }
            assert!(next.push(y, &line));
            assert!(direct.push(y, &line));
        }
        let result = next.finish().unwrap();
        let reference = direct.finish().unwrap();
        assert_eq!(reference.size, result.size);
        assert_eq!(reference.cost(), result.cost());
        assert!(reference.bgra() == result.bgra());
    }
}
