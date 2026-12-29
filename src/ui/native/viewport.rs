//! Native logical scroll positions and presentation-only movement.

use super::{Key, LogicalRect};
use std::sync::Arc;

/// App-owned vertical position of an opt-in native viewport, in logical pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NativeViewportPosition {
    Offset(u32),
    Tail,
    /// Hold a keyed content block at the given signed offset from its top. If
    /// the block is removed or hidden, the previous absolute offset is clamped.
    Anchor {
        key: Key,
        offset: i32,
        fallback: u32,
    },
}

/// A movement proposed by the native view. The application may adopt this
/// position through its existing presentation action route.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NativeViewportScroll {
    pub key: Key,
    pub position: NativeViewportPosition,
    pub offset: u32,
    pub max_offset: u32,
}

/// The resolved, clamped position and range for one viewport in the display list.
#[derive(Clone, Debug)]
pub struct NativeViewport {
    pub offset: u32,
    pub max_offset: u32,
    pub height: u32,
    blocks: Arc<[ViewportBlock]>,
}

#[derive(Clone, Debug)]
pub(super) struct ViewportBlock {
    pub key: Key,
    pub top: u32,
    pub height: u32,
}

impl NativeViewport {
    pub(super) fn new(
        position: &NativeViewportPosition,
        height: u32,
        content_height: u32,
        mut blocks: Vec<ViewportBlock>,
    ) -> Self {
        let max_offset = content_height.saturating_sub(height);
        blocks.sort_by_key(|block| block.top);
        let requested = match position {
            NativeViewportPosition::Offset(offset) => *offset,
            NativeViewportPosition::Tail => max_offset,
            NativeViewportPosition::Anchor {
                key,
                offset,
                fallback,
            } => blocks
                .iter()
                .find(|block| &block.key == key)
                .map_or(*fallback, |block| {
                    let within_block = (*offset).min(block.height.saturating_sub(1) as i32);
                    block.top.saturating_add_signed(within_block)
                }),
        };
        Self {
            offset: requested.min(max_offset),
            max_offset,
            height,
            blocks: blocks.into(),
        }
    }

    fn movement(&self, key: &Key, delta: i32) -> Option<NativeViewportScroll> {
        let offset = self
            .offset
            .saturating_add_signed(delta)
            .min(self.max_offset);
        if offset == self.offset {
            return None;
        }
        let next = self.blocks.partition_point(|block| block.top <= offset);
        let current = next
            .checked_sub(1)
            .and_then(|index| self.blocks.get(index))
            .filter(|block| offset < block.top.saturating_add(block.height));
        let position = current.or_else(|| self.blocks.get(next)).map_or(
            NativeViewportPosition::Offset(offset),
            |block| NativeViewportPosition::Anchor {
                key: block.key.clone(),
                offset: offset as i32 - block.top as i32,
                fallback: offset,
            },
        );
        Some(NativeViewportScroll {
            key: key.clone(),
            position,
            offset,
            max_offset: self.max_offset,
        })
    }
}

pub(super) struct NativeViewportRegion {
    pub key: Key,
    pub clip: LogicalRect,
    pub viewport: NativeViewport,
}

impl NativeViewportRegion {
    pub(super) fn scroll(&self, delta: i32) -> Option<NativeViewportScroll> {
        self.viewport.movement(&self.key, delta)
    }

    pub(super) fn page(&self, down: bool) -> Option<NativeViewportScroll> {
        let height = self.clip.height as i32;
        self.scroll(if down { height } else { -height })
    }
}
