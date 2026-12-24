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

### 4. The Great Yeti Heist (`toys/yeti-heist`) — *Live (Vertical 2 — Skyward Momentum Pivot)*
- **Interaction:** 1-button rope swing (supports both tap-toggle and press-hold-release). Hook the highlighted sky star, pump your swing, and release on the upswing to fling faster and higher; streams of presents are snatched automatically on contact.
- **Simulation:** Pure skyward bungee-and-winch momentum physics with tangential swing pumping, 2D velocity-aware star targeting (seamless horizontal & vertical climbing), and Comet Boost Stars. No rooftops or floor obstacles — missing all the stars drops you into the snowbank below, where you stick headfirst with your feet kicking until the North Pole Snowplow barrels in and runs you over.
- **Loop:** Non-linear procedural alpine sky spanning Valley, Cloud Deck, High Sky, Aurora, and limitless Starlight bands. Vertical ladders, split highways, cathedral sky arches, diamonds, and aurora spires reward building speed and climbing higher with richer altitude-multiplied present streams that lightly fuel your speed.
- **Future ideas:** Daily seeded sky constellations, wind-draft rings, trick-flip bonuses on steep vertical launches, and unlockable winter costumes.

### 5. Elf Star Squad (`toys/elf-star-squad`) — *Live (Vertical 1)*
- **Interaction:** 1-button drop. A balloon sweeps a caped hero elf back and forth over the squad; tap to let go and land on the shoulders below. A landing marker turns green for a Perfect, gold for a wobbly catch, red for a miss.
- **Simulation:** The elf tower is an inverted pendulum pivoting at the anchor elf's boots — gravity pulls it toward its lopsided centre of mass while the elves below push back with a balancing torque that saturates. Off-centre landings kick it, gusts shove it (and the falling recruit), wide Bakers and tiny Apprentices shift the weight, and Perfect landings settle the squad back toward plumb. Stack a staircase and the whole squad goes TIMBER into the snowbank.
- **Loop:** Cottage Fir (6 elves) → Village Spruce → Workshop Pine → North Pole Giant (16 elves in a blizzard). Fairy lights switch on as the tower climbs; the final recruit is the Star Bearer who crowns the tree. Three spare elves, Perfect combos, 3-star ratings and per-tree best scores. Append `?demo` to the URL to watch the squad play itself.
- **Future ideas:** Hold-to-parachute slow falls, reindeer fly-bys that buffet the tower, a co-op "lean left/right" counterbalance button, and an endless how-high-can-you-go mode.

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
