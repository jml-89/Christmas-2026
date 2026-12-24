# North Pole Arcade — Toy Ideas Backlog

Small, tactile, festive WebGL2 toys built on the shared minimal-dependency Rust + WebAssembly `engine` crate (`crates/engine`). Every toy pairs a **dead-simple interaction mechanism** (1–4 taps or a single gesture) with **juicy, slightly chaotic simulation physics**.

---

## Live Toys

### 0. Elf Bowling (`toys/elf-bowling`) — *Live*
- **Interaction:** 4-tap golf-style timing meter (Position → Direction → Spin → Power).
- **Simulation:** Rigid-body Skid → Hook → Roll ball physics, capsule-capsule elf pins, curved ice lanes, 3D launch ramps, downhill mogul heightfields, and an Olympic ski jump chasm across 6 North Pole alleys.

### 2. Santa's Chimney Drop (`toys/chimney-drop`) — *Live (Vertical 1)*
- **Interaction:** 1-button tap to drop a gift as Santa's sleigh sweeps back and forth over a snowy low-poly village; a bombsight arc previews the drop and turns green on a clean swish.
- **Simulation:** Inherited sleigh momentum, steady breezes and shifting gusts (telegraphed by streaking snow, drifting chimney smoke and swinging weathervanes), and tumbling gifts with spin + Coulomb friction that slide off snowy pitched roofs, rattle off chimney rims, and boing off snowmen and striped awnings. Deliveries light up each house, chain a combo multiplier, and score Swish / Bank Shot / Trick Shot bonuses.
- **Courses:** Calm Suburbia → Steep Alpine Roofs → Blustery Chimney Alley → Supersonic Reindeer Blitz (procedurally generated streets, 3-star ratings, per-course best scores).
- **Future ideas:** Hold-to-charge heavy gifts, chimney-hopping cats that swat gifts away, moving targets (carolers with open sacks), and a zen endless-street mode.

### 3. Penguin Curling (`toys/penguin-curling`) — *Live (Vertical 1)*
- **Interaction:** 2-tap delivery (Aim → Weight) with a live curling path preview, then rapid tapping while the penguin slides to sweep the ice ahead of it. A curl toggle flips the handle left/right.
- **Simulation:** Belly-sliding penguin "stones" with curl that bites hardest as they slow, elastic multi-stone caroms with spin transfer, and a dynamic ice grid — sweeping polishes a slick lane that cuts friction, straightens the curl, and stays fast for the next few stones before refreezing. Grumpy snowmen guard the house (and squat on the button) in later ends until somebody bowls them out the back.
- **Modes:** Solo vs a CPU skip (Rookie or Champion) that plans by playing candidate shots out on a fork of the real simulation, or 2-player hot-seat. Four ends of four stones each with proper curling scoring, last-stone hammer, hog line, and an extra end to break ties.
- **Future ideas:** Sleigh-bell stones with jingling collisions, free-guard-zone rule, sweeping the rival's stone past the tee line, online play, and a skins/tournament ladder.

### 4. The Great Yeti Heist (`toys/yeti-heist`) — *Live (Vertical 1)*
- **Interaction:** 1-button rope swing. Tap to lasso the highlighted star lantern, tap again to let go; presents are snatched automatically on contact. Tap from a standstill on a roof to hop.
- **Simulation:** A yeti on a springy, self-reeling rope with a loot sack on a strap. Every present adds weight: the rope stretches further, the reel-in that pumps each swing slows down, and the fatter, lower sack tugs the yeti about and snags on roofs. Hard roof landings spill presents; the street ends the run.
- **Loop:** Endless procedural skyline. Small / medium / big presents trade value against weight, getaway sleds bank the sack (with a bonus for bigger hauls) and reset the weight, and the waking town rolls up behind you to punish dawdling. Only banked loot scores.
- **Future ideas:** Rope-snap when badly overloaded, guard-dog and chimney-smoke hazards, wind gusts, golden "whale" presents, daily seeded skylines, and unlockable thieves.

---

## In Progress

### 1. Snowball Siege — Gingerbread Forts (`toys/snowball-siege`) — *In Progress (Vertical 1)*
- **Interaction:** 2-tap catapult launcher (Elevation Angle → Tension Power) with high-contrast 3D trajectory preview and optional mid-flight Ornament Bomb detonation.
- **Simulation:** 2D planar rigid-body OBB/circle physics rendered in chunky low-poly 3D — toppling gingerbread walls, shattering glacial ice blocks, chain-reaction Ornament Keg blasts, and heckling garrison elves tumbling out of collapsing forts.
- **Future ideas:** Wind gusts, bouncy candy-cane trampolines, split-shot Triple Snowball ammo, multi-fort campaign scoring, and elf counter-taunts.

---

## Backlog

### 4. Overloaded Sleigh (3D Gift Stacker)
- **Interaction:** 1-tap drop from a gently swinging candy-cane crane.
- **Simulation:** Full 3D center-of-mass balance, friction, and rocking sleigh suspension as you stack oddly proportioned gifts, heavy fruitcakes, and wobbly snowmen higher and higher while surviving wind gusts—until greed triggers a slow-motion avalanche collapse.
