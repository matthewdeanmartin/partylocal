//! The tables of `state`: `miniframework::table` over our stored records.
pub use miniframework::table::*;

miniframework::table_rows!(
    crate::messages::StoredPerson,
    crate::messages::StoredHousehold,
    crate::messages::StoredGroup,
    crate::messages::StoredAuditBlock,
    crate::messages::StoredEvent,
    crate::messages::StoredRsvpBlock,
    crate::messages::StoredSeries,
    crate::messages::StoredInbox,
    crate::messages::StoredInvite,
    crate::messages::StoredJob,
    crate::messages::StoredChannel
);
