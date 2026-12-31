use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack_wire::WireItemCost;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_protocol::Error;

use mcrs_minecraft_protocol::{Decode, Encode, Result};
use mcrs_minecraft_wire::Sink;

#[derive(Clone, Debug, PartialEq)]
pub struct MerchantOffer {
    pub cost_a: WireItemCost,
    pub result: WireStack,
    pub cost_b: Option<WireItemCost>,
    pub uses: i32,
    pub max_uses: i32,
    pub xp: i32,
    pub special_price_diff: i32,
    pub price_multiplier: f32,
    pub demand: i32,
}

impl MerchantOffer {
    pub fn is_out_of_stock(&self) -> bool {
        self.uses >= self.max_uses
    }
}

fn sells_a_stack(result: &WireStack) -> bool {
    result
        .kind()
        .is_some_and(|kind| kind.0 != Item::Air.id().number())
}

fn costs_an_item(cost: &WireItemCost) -> bool {
    cost.kind().0 != Item::Air.id().number()
}

impl Encode for MerchantOffer {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        if !sells_a_stack(&self.result) {
            return Err(Error::invalid("Empty ItemStack not allowed"));
        }
        self.cost_a.encode(out)?;
        self.result.encode(out)?;
        self.cost_b.encode(out)?;
        self.is_out_of_stock().encode(out)?;
        self.uses.encode(out)?;
        self.max_uses.encode(out)?;
        self.xp.encode(out)?;
        self.special_price_diff.encode(out)?;
        self.price_multiplier.encode(out)?;
        self.demand.encode(out)
    }
}

impl Decode<'_> for MerchantOffer {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let cost_a = WireItemCost::decode(r)?;
        if !costs_an_item(&cost_a) {
            return Err(Error::invalid("An item cost of air is not allowed"));
        }
        let result = WireStack::decode(r)?;
        if !sells_a_stack(&result) {
            return Err(Error::invalid("Empty ItemStack not allowed"));
        }
        let cost_b: Option<WireItemCost> = Option::decode(r)?;
        if !cost_b.as_ref().is_none_or(costs_an_item) {
            return Err(Error::invalid("An item cost of air is not allowed"));
        }
        let out_of_stock = bool::decode(r)?;
        let uses = i32::decode(r)?;
        let max_uses = i32::decode(r)?;
        Ok(Self {
            cost_a,
            result,
            cost_b,
            uses: if out_of_stock { max_uses } else { uses },
            max_uses,
            xp: i32::decode(r)?,
            special_price_diff: i32::decode(r)?,
            price_multiplier: f32::decode(r)?,
            demand: i32::decode(r)?,
        })
    }
}
