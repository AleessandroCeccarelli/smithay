use std::{
    os::unix::io::{AsFd, OwnedFd},
    sync::atomic::Ordering,
};

use wayland_protocols::ext::data_control::v1::server::ext_data_control_source_v1::ExtDataControlSourceV1;
use wayland_protocols::wp::primary_selection::zv1::server::zwp_primary_selection_source_v1::ZwpPrimarySelectionSourceV1 as PrimarySource;
use wayland_protocols_wlr::data_control::v1::server::zwlr_data_control_source_v1::ZwlrDataControlSourceV1;
use wayland_server::{protocol::wl_data_source::WlDataSource, Resource};

use crate::utils::IsAlive;
use crate::wayland::selection::primary_selection::PrimarySourceUserData;

use super::data_device::DataSourceUserData;
use super::ext_data_control::ExtDataControlSourceUserData;
use super::private::selection_dispatch;
use super::wlr_data_control::DataControlSourceUserData;
use super::SelectionTarget;

/// The source of the selection data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSource {
    /// The selection source provider.
    pub(crate) provider: SelectionSourceProvider,
}

impl SelectionSource {
    /// Stable Wayland client identity that owns this source.
    pub fn client_id(&self) -> Option<wayland_server::backend::ClientId> {
        self.provider.client_id()
    }

    /// Mime types associated with the source.
    pub fn mime_types(&self) -> Vec<String> {
        self.provider.mime_types()
    }

    /// Sends one offered representation to the supplied file descriptor.
    ///
    /// The caller is responsible for closing the descriptor after the
    /// transfer. This is the protocol-level primitive used by clipboard
    /// adapters that expose bounded application-facing streams.
    pub fn send(&self, mime_type: String, fd: OwnedFd) {
        self.provider.send(mime_type, fd);
    }

    /// Notifies the owning client that this selection source is no longer valid.
    pub fn cancel(&self) {
        self.provider.cancel();
    }

    /// Returns whether the owning client still has a live selection source.
    pub fn is_alive(&self) -> bool {
        self.provider.alive()
    }
}

/// Provider of the selection data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionSourceProvider {
    /// The source was from the regular data device.
    DataDevice(WlDataSource),
    /// The primary selection was used as a source.
    Primary(PrimarySource),
    /// The data control selection was used as source.
    WlrDataControl(ZwlrDataControlSourceV1),
    /// The data control selection was used as source.
    ExtDataControl(ExtDataControlSourceV1),
}

impl SelectionSourceProvider {
    /// Returns the owning Wayland client identity while its resource exists.
    pub fn client_id(&self) -> Option<wayland_server::backend::ClientId> {
        match self {
            Self::DataDevice(source) => source.client().map(|client| client.id().clone()),
            Self::Primary(source) => source.client().map(|client| client.id().clone()),
            Self::WlrDataControl(source) => source.client().map(|client| client.id().clone()),
            Self::ExtDataControl(source) => source.client().map(|client| client.id().clone()),
        }
    }

    /// Mark selection source as no longer valid.
    ///
    /// The cancelled event is sent at most once, even when the compositor's
    /// selection lifecycle and an external clipboard policy revoke it together.
    pub fn cancel(&self) {
        match self {
            Self::DataDevice(source) => {
                if let Some(data) = source.data::<DataSourceUserData>() {
                    if !data.cancelled.swap(true, Ordering::AcqRel) {
                        source.cancelled();
                    }
                }
            }
            Self::Primary(source) => {
                if let Some(data) = source.data::<PrimarySourceUserData>() {
                    if !data.cancelled.swap(true, Ordering::AcqRel) {
                        source.cancelled();
                    }
                }
            }
            Self::WlrDataControl(source) => {
                if let Some(data) = source.data::<DataControlSourceUserData>() {
                    if !data.cancelled.swap(true, Ordering::AcqRel) {
                        source.cancelled();
                    }
                }
            }
            Self::ExtDataControl(source) => {
                if let Some(data) = source.data::<ExtDataControlSourceUserData>() {
                    if !data.cancelled.swap(true, Ordering::AcqRel) {
                        source.cancelled();
                    }
                }
            }
        }
    }

    /// Returns whether this source has already received its cancellation event.
    pub fn is_cancelled(&self) -> bool {
        match self {
            Self::DataDevice(source) => source
                .data::<DataSourceUserData>()
                .is_none_or(|data| data.cancelled.load(Ordering::Acquire)),
            Self::Primary(source) => source
                .data::<PrimarySourceUserData>()
                .is_none_or(|data| data.cancelled.load(Ordering::Acquire)),
            Self::WlrDataControl(source) => source
                .data::<DataControlSourceUserData>()
                .is_none_or(|data| data.cancelled.load(Ordering::Acquire)),
            Self::ExtDataControl(source) => source
                .data::<ExtDataControlSourceUserData>()
                .is_none_or(|data| data.cancelled.load(Ordering::Acquire)),
        }
    }

    /// Send the data with the specified `mime_type` using the given `fd`.
    pub fn send(&self, mime_type: String, fd: OwnedFd) {
        if self.is_cancelled() {
            return;
        }
        selection_dispatch!(self; Self(source) => source.send(mime_type, fd.as_fd()))
    }

    /// Check whether the given selection source contains provided `mime_type`.
    pub fn contains_mime_type(&self, mime_type: &String) -> bool {
        match self {
            Self::DataDevice(source) => {
                let data: &DataSourceUserData = source.data().unwrap();
                data.inner.lock().unwrap().mime_types.contains(mime_type)
            }
            Self::Primary(source) => {
                let data: &PrimarySourceUserData = source.data().unwrap();
                data.inner.lock().unwrap().mime_types.contains(mime_type)
            }
            Self::WlrDataControl(source) => {
                let data: &DataControlSourceUserData = source.data().unwrap();
                data.inner.lock().unwrap().mime_types.contains(mime_type)
            }
            Self::ExtDataControl(source) => {
                let data: &ExtDataControlSourceUserData = source.data().unwrap();
                data.inner.lock().unwrap().mime_types.contains(mime_type)
            }
        }
    }

    /// Get the mime types associated with the given source.
    pub fn mime_types(&self) -> Vec<String> {
        match self {
            Self::DataDevice(source) => {
                let data: &DataSourceUserData = source.data().unwrap();
                data.inner.lock().unwrap().mime_types.clone()
            }
            Self::Primary(source) => {
                let data: &PrimarySourceUserData = source.data().unwrap();
                data.inner.lock().unwrap().mime_types.clone()
            }
            Self::WlrDataControl(source) => {
                let data: &DataControlSourceUserData = source.data().unwrap();
                data.inner.lock().unwrap().mime_types.clone()
            }
            Self::ExtDataControl(source) => {
                let data: &ExtDataControlSourceUserData = source.data().unwrap();
                data.inner.lock().unwrap().mime_types.clone()
            }
        }
    }
}

impl IsAlive for SelectionSourceProvider {
    #[inline]
    fn alive(&self) -> bool {
        !self.is_cancelled() && selection_dispatch!(self; Self(source) => source.alive())
    }
}

/// The selection used by the compositor UI elements, like EGUI panels.
#[derive(Debug, Clone)]
pub struct CompositorSelectionProvider<U: Clone + Send + Sync + 'static> {
    /// The target used for the end compositor selection.
    pub ty: SelectionTarget,
    pub mime_types: Vec<String>,
    pub user_data: U,
}
