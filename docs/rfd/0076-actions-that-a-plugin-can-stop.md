# RFD 76: Actions that a plugin can stop or take over

- Authors: dsudomoin
- State: prediscussion
- Labels: plugins, architecture

This RFD states the events of an action that a plugin can refuse or do in its own way: the use of an
item, the hit of a projectile, and later the break of a block. Read it before you add an event that lets a
plugin stop something.

The choices in this document are proposals of the author. The maintainer has not decided them.

## Problem

Two plugins can want different things from one action. A region plugin wants that nobody uses a block of the
region. A wand plugin wants to cast a spell on each click. Both hear the same event.

An event with one answer, "claim", does not serve both. The first plugin that claims wins, and it acts at
once. Bevy 0.20 calls the observers of one event in an arbitrary order. Thus the wand can win, and the region
plugin hears of the click after the spell is cast. No plugin can repair that from the outside.

The events that `main` has do not have this problem, because each of them only refuses. `RequestCheck` of the
inventory and `MenuOpenCheck` collect refusals, and the effect comes after the last observer. The order of the
observers changes nothing. But a refusal is not enough for the wand: it does not only stop the click, it
replaces what the click does.

## What is known

- **Read in the source of Bevy 0.20.1**: the observers of an event are in an `EntityHashMap`, and the
  documentation says that their order is arbitrary.
- **Read in this repository**: `RequestCheck::deny`, `MenuOpenCheck::refuse`, the field `cancelled` of the chat
  and command events, and `PendingHits::retain` all refuse. None of them lets a plugin take over.
- **Read in the public documentation of other servers**: Paper gives a refusal through a cancelled event and an
  order through priorities. Fabric returns "fail" and "success" as different answers. Minestom has a
  cancelled event and an ordered tree.
- **Assumption**: more than one plugin for each action is the normal case on a server.

## Proposal

An action that a plugin can stop or take over has three events, in this order:

1. **The check.** Each observer can deny. Nobody acts. One denial is enough, and no observer can lift it.
2. **The claim.** It comes only when nobody denied. The first observer that claims gets `true` and acts at once.
   Each later one gets `false` and does nothing.
3. **The result.** It always comes, and it has the state: open, refused with a reason, or claimed. The vanilla
   behaviour acts on an open result, as each plugin does that adds behaviour and does not replace it.

The names are `XCheck` with `deny()`, `XClaim` with `claim()`, and a request or a report with `state()`.

| Rule | Reason |
|---|---|
| A check has no reason and no name of the plugin | No plugin reads them. Add them when one does. |
| A denial covers the smallest unit of the action | A plugin that forbids a chest does not forbid the bow in the same click. |
| A claim covers everything that the action still brings | One click must not cast two spells. |
| The engine refuses first, the plugins later | A plugin never sees a click that is out of reach. |
| All three events have the entity that acts as their target | A plugin can watch one player or one projectile. |

An action that nobody takes over needs no claim. A menu, a command and a block break have the check and the
result only.

The use of an item (`docs/spec/item-use.md`, section 5) follows this rule first. The hit of a projectile is the
second user. The break of a block is the next one, because no plugin can stop it today (#283).

## Options that this proposal does not take

- **One event, the first claim wins.** It has fewer events. It gives no reliable refusal, and a later refusal
  would change what `claim` means for each plugin.
- **One event with `deny` and `claim`, and everybody acts on the result.** The plugin that claims must then find out
  that it won, so the event needs an identity of the plugin. Each plugin needs two observers for one effect.
- **Numbers for a priority.** Bevy has no order of observers. The engine would need its own list of callbacks, and two
  plugins with the same number have the first problem again.
- **A queue and system sets, as `PendingHits` has.** That is right for damage, which is a batch. A packet must
  take effect before the next packet of the tick, so a click cannot wait for a set.
- **A generic event type for all actions.** The rule is common, the data is not. A generic type would save a few
  lines and hide the name of the action.

## Costs

- Each click and each hit has one more trigger. The limit of 20 clicks for each player and tick bounds the first
  one, and the number of hits bounds the second one.
- A plugin author must choose the right event. The page "Players" of the site starts with a table for that choice.

## Objections

- **"Two observers of the claim still have no order."** That is true. Two plugins that both want to replace one
  click are in conflict, and an order of the engine would only hide it. The loser gets `false` and can say so.
- **"A plugin can act in the check."** Nothing prevents it. The event gives `deny` and the request only, and the documentation
  forbids an effect there.
- **"The older events have other names."** `refuse()` and `cancelled` stay until their code is touched for another
  reason. They only refuse, so they already agree with step 1.

## What would reopen this

- Bevy gets an order between observers. Then one event could be enough.
- A real server where two plugins must take over the same action in a fixed order.
