use mcrs_voxel::ColumnPos;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubscriptionId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnRequest {
    Want {
        column: ColumnPos,
        subscription: SubscriptionId,
    },
    Drop(ColumnPos),
}
