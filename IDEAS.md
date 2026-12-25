# North Pole Arcade — Toy Ideas Backlog

Small, tactile, festive WebGL2 toys built on the shared minimal-dependency Rust + WebAssembly `engine` crate (`crates/engine`). Every toy pairs a **dead-simple interaction mechanism** (1–4 taps or a single gesture) with **juicy, slightly chaotic simulation physics**.

---

## Live Toys

### 0. Elf Bowling (`toys/elf-bowling`) — *Live*
- **Interaction:** 4-tap golf-style timing meter (Position → Direction → Spin → Power).
- **Simulation:** Rigid-body Skid → Hook → Roll ball physics, capsule-capsule elf pins, curved ice lanes, 3D launch ramps, downhill mogul heightfields, and an Olympic ski jump chasm across 6 North Pole alleys.

### 0b. Elf Bowling 2: Strike Back! (`toys/elf-bowling-2`) — *Live*
- **Sequel pivot:** The elves unionized — living racks, 4 selectable Workshop Special Balls with a **5th-tap mid-roll Super Power**, pinball bank-shot rails, and a **6-round Roguelike Championship** with a Workshop Pro Shop upgrade draft between rounds culminating in the Giant Crowned Kingpin Boss.
- **Interaction:** Same 1-button 4-tap swing (`Click / Tap / Space`), plus a **5th tap mid-roll** to trigger your ball's signature physics power (`Triple Split` bursts into 3–5 live balls; `Avalanche` grows bigger/heavier as it rolls and slams with a shockwave; `Cracker Bomb` detonates a radial blast; `Star Pinball` bounces off rails with no gutters and Magnet-Snaps at elves). Swap balls with `1–4` or the bottom rack pills.
- **Simulation:** Multi-ball 3D rigid-body simulation (`Vec<Ball>` with ball-ball collisions), dynamic snowball growth, pinball rail bank shots, radial shockwave impulses, scurrying Dodger elves, fruitcake-armored Heavy Baker elves, fuse-lit chain-detonating Cracker elves, and a towering Kingpin boss with a detachable flying crown.
- **Modes:** Championship (6 escalating arenas + Pro Shop drafts), Endless Chaos (3 hearts, infinite perk stacking), and Practice on any of the 6 stages. Append `?demo` to watch the autopilot bowl.

### 2. Santa's Chimney Drop (`toys/chimney-drop`) — *Live (Vertical 1)*
- **Interaction:** 1-button tap to drop a gift as Santa's sleigh sweeps back and forth over a snowy low-poly village; a bombsight arc previews the drop and turns green on a clean swish.
- **Simulation:** Inherited sleigh momentum, steady breezes and shifting gusts (telegraphed by streaking snow, drifting chimney smoke and swinging weathervanes), and tumbling gifts with spin + Coulomb friction that slide off snowy pitched roofs, rattle off chimney rims, and boing off snowmen and striped awnings. Deliveries light up each house, chain a combo multiplier, and score Swish / Bank Shot / Trick Shot bonuses.
- **Outer loop — the Christmas Eve Route:** one night flown against a dawn clock. Streets chain together (the four archetypes in rotation, longer and quicker each stop up to a cap); the sack of gifts and the combo carry from street to street; lighting a whole street buys seconds back (more if no gift was lost, less with every stop, so dawn always comes) and earns a stop at the **elf depot**, where three chimneys each stand for a perk and you choose by timing one free drop down the one you want. Perks bend the kernel itself — chimney magnets (near-misses curve in), decaf reindeer (slower sleigh and clock), combo mittens, night owl, golden wrapping, bigger sack, jingle bells (higher combo cap), milk & cookies. The bombsight flies its preview through the real gusts, so green is a promise. The sky pinks as time runs out; dawn ends the night and banks a best-night score.
- **Practice streets:** Calm Suburbia → Steep Alpine Roofs → Blustery Chimney Alley → Supersonic Reindeer Blitz (fixed streets, 3-star ratings, per-street best scores); reached with keys 1-4, N or the mode button, and a tap after the fourth returns to the Night Route (key 0). Append `?demo` to the URL to watch Santa fly himself.
- **Future ideas:** Hold-to-charge heavy gifts, chimney-hopping cats that swat gifts away, moving targets (carolers with open sacks), a daily seeded route, and a persistent Nice List of unlocks between nights.

### 3. Penguin Curling (`toys/penguin-curling`) — *Live (Vertical 1)*
- **Interaction:** 2-tap delivery (Aim → Weight) with a live curling path preview, then rapid tapping while the penguin slides to sweep the ice ahead of it. A curl toggle flips the handle left/right.
- **Simulation:** Belly-sliding penguin "stones" with curl that bites hardest as they slow, elastic multi-stone caroms with spin transfer, and a dynamic ice grid — sweeping polishes a slick lane that cuts friction, straightens the curl, and stays fast for the next few stones before refreezing. Grumpy snowmen guard the house (and squat on the button) in later ends until somebody bowls them out the back.
- **Modes:** Solo vs a CPU skip (Rookie or Champion) that plans by playing candidate shots out on a fork of the real simulation, or 2-player hot-seat. Four ends of four stones each with proper curling scoring, last-stone hammer, hog line, and an extra end to break ties.
- **Future ideas:** Sleigh-bell stones with jingling collisions, free-guard-zone rule, sweeping the rival's stone past the tee line, online play, and a skins/tournament ladder.

### 4. The Great Yeti Heist (`toys/yeti-heist`) — *Live (Vertical 3 — Downhill Getaway)*
- **Interaction:** One button. HOLD to dive (heavy), RELEASE to soar (light). Dive down the slopes for speed, let go up the far side to take off, then dive back onto the next downslope.
- **Simulation:** A sled on a smooth procedural snow slope: slope-following momentum with real take-offs where the hill curves away, a dive that nearly triples gravity, and landings judged by how the sled meets the snow — *Slick* (dived onto a downslope after real air: keep all your speed plus a kick that grows with hang time, loot multiplier up), *Bump* (floated into a hill: some speed lost), *Belly flop* (dived onto the flat: multiplier down) or *Wipeout* (dived into an uphill face: speed gone, a third of the sack spilled). The snow is colour-coded (mint = slick, rose = wipeout) and a landing marker shows where a dive started now would come down.
- **Loop:** The yeti has swiped Santa's sack and the alarm has shaken an avalanche loose. Presents only score once they are banked at a yeti stash cave; whatever is still in the sack when the avalanche wins is lost. Every cave holds the avalanche up for a breath, then it comes back faster. Hills, rollers, cliffs, kickers and frozen lakes mix in as the legs get longer.
- **Debug:** `?demo` lets an autopilot play (attract mode); `?demo=coast` never dives.
- **Future ideas:** Daily seeded mountain, ghost of your best run, elf snowmobile patrols, unlockable sleds.

### 5. Overloaded Sleigh (`toys/overloaded-sleigh`) — *Live (Vertical 1)*
- **Interaction:** 1-tap drop from a swinging candy-cane workshop crane onto Santa's spring-suspended sleigh, with a live color-coded drop trajectory and landing halo (Dead Center, Counterbalance, Safe, Risky).
- **Simulation:** Coupled sleigh runner spring-damper suspension, elastic tower cantilever sway, multi-joint center-of-mass + wind-torque stability across 7 festive cargo types (Wrapped Gift Boxes, Wide Ski Boxes, 3× heavy Grandma's Fruitcakes, Jolly Snowmen, Potted Spruce Trees, Gingerbread Cottages, and slick 2× Golden Snowglobes), telegraphed North Pole wind gusts, Clutch Save counterbalancing, Santa-hat bonks, and a slow-motion avalanche collapse with startled reindeer.
- **Shifts:** Calm Shift → Blizzard Rush → Fruitcake Express across 5 altitude zones (Workshop Courtyard → Pine Canopy → Cloud Deck → Aurora Borealis → North Star Summit).

### 6. Overloaded Sleigh: Fable Edition (`toys/overloaded-sleigh-fable`) — *Live (Vertical 1)*
An independent second take on the same backlog idea, kept alongside toy 5 for comparison.
- **Interaction:** 1-tap drop from a candy-cane gantry crane sweeping back and forth above Santa's sleigh; a drop line previews the fall and turns green (it'll stay), gold (perfect centred stack), amber (clips an edge) or red (straight into the snow).
- **Simulation:** The sleigh deck rocks on a sprung pivot driven by the true centre of mass of everything aboard — off-centre loads lean it, landing thumps set it swaying, and a tall pile behaves like an inverted pendulum until it runs away. Every gift is its own body resting in the tilting sleigh frame with Coulomb friction (ice blocks slither first); gifts can sit side by side, bridge gaps across neighbouring columns, topple when their gravity line leaves their support, and cascade into avalanches when a supporter goes. Gusts push on the pile and bend falling gifts.
- **Gifts:** Presents, long toboggan boxes (great bridges), tall boxes, heavy fruitcakes, wobbly snowmen, slippery ice blocks and big toy crates.
- **Modes:** Classic (calm, then gusty), Blizzard (gusts and ice from the first gift) and Heavy Haul (fruitcakes and crates on a faster crane). Three spills end the run; per-mode best scores. Press **A** for a cautious demo autopilot.
- **Future ideas:** True rigid-body tumbling between neighbouring gifts, a bungee-strap power-up that pins a layer down, and elves that shove the pile back upright.

### 7. Elf Star Squad (`toys/elf-star-squad`) — *Live (Vertical 1)*
- **Interaction:** 1-button drop. A balloon sweeps a caped hero elf back and forth over the squad; tap to let go and land on the shoulders below. A landing marker turns green for a Perfect, gold for a wobbly catch, red for a miss.
- **Simulation:** The elf tower is an inverted pendulum pivoting at the anchor elf's boots — gravity pulls it toward its lopsided centre of mass while the elves below push back with a balancing torque that saturates. Off-centre landings kick it, gusts shove it (and the falling recruit), wide Bakers and tiny Apprentices shift the weight, and Perfect landings settle the squad back toward plumb. Stack a staircase and the whole squad goes TIMBER into the snowbank.
- **Loop:** Cottage Fir (6 elves) → Village Spruce → Workshop Pine → North Pole Giant (16 elves in a blizzard). Fairy lights switch on as the tower climbs; the final recruit is the Star Bearer who crowns the tree. Three spare elves, Perfect combos, 3-star ratings and per-tree best scores. Append `?demo` to the URL to watch the squad play itself.
- **Future ideas:** Hold-to-parachute slow falls, reindeer fly-bys that buffet the tower, a co-op "lean left/right" counterbalance button, and an endless how-high-can-you-go mode.

### 8. Not a Creature Was Stirring (`toys/silent-night`) — *Live (Vertical 1)*
The arcade's first stealth toy, and the first where the button means *stop*.
- **Interaction:** 1-button freeze. Santa tiptoes across the living room entirely on his own; tap and he strikes a pose mid-step, tap again and he sets off (holding the button works as "hold your breath"). Anything that looks at him while he is still moving catches him.
- **Simulation:** Momentum is the whole game — the longer Santa walks the faster he scurries, the faster he scurries the further he skids when told to stop, and a hard stop sets the sleigh bells on his sack jingling. Dogs doze deeply but hear the bells; cats give short warnings and sometimes look twice; a kid on the landing sweeps a flashlight across the carpet and swings it toward any noise. Hold a pose too long and Santa's balance goes.
- **Loop:** Cozy Cottage → Townhouse → Mistletoe Manor → Grand Lodge, each a longer room with more (and overlapping) watchers. Three cookies, a sunrise clock that turns the windows pink, "Phew!" / "Smooth!" streaks for cutting it fine, "Ghosted" bonuses for crossing a watched stretch without stopping, 3-star ratings and per-house best scores. Append `?demo` to the URL to watch Santa sneak by himself.
- **Future ideas:** A cuckoo clock that masks noise while it chimes, creaky floorboards, a robot vacuum patrolling the runner, a return trip up the chimney, and a two-Santa relay.

### 9. Nutcracker Parade (`toys/nutcracker-parade`) — *Live (Vertical 2 — the Super-Auto-Pets pivot)*
The arcade's auto-battler: choose a line, give it a trinket, then watch it fight. Vertical 1 had a claw to time in the draft and a drum to hit on the beat in battle; both are gone — every decision is now made before the fight and nothing in it depends on reflexes.
- **Interaction:** tap a toy on the shelf, then a spot on your five-toy line (an empty spot, between two toys to squeeze in, a matching toy to merge, or — when full — a toy to swap out). Tap two of your toys to swap them. One big button moves to the next phase. The battle takes no input; a tap only fast-forwards it.
- **Three phases:** ① *Line up* — 3 picks from five toys on the first wave, 2 after. ② *Trinket* — one of three trinkets for one toy; it keeps it for the run. ③ *Watch.*
- **Simulation:** fully deterministic, no clock and no dice. The two front figures trade blows at the same moment; tricks are triggers that queue up and set each other off. Tin Soldier shoots when the toy ahead of him strikes; Nutcracker ignores armor and grows on a knockout; Toy Cannon opens with a shell on the back mouse; Teddy passes a hug back when hurt; Jack-in-the-Box bursts over every mouse when he falls; Drummer Boy drills the two toys ahead; Ballerina strikes, twirls to the back and sharpens; Angel blesses the front toy when a friend falls; Nesting Doll opens into smaller dolls; Wind-up Robot overheats when hurt; Rocking Horse rears up whenever a friend is summoned. Trinkets: Toy Sword, Thimble, Party Cracker, Bubble Wrap, Gingerbread Cookie (leaves a gingerbread man), Tinsel Whip, Hot Cocoa, Wind-up Key (doubles the holder's trick). Mice: Troopers, Pips, armored Shield-bearers, Cheese Slingers that hit your back toy, Brutes that get angrier, Bombers that go off over your first two toys, and the Mouse King, who sweeps two toys and whistles up Pips.
- **Loop:** copies merge to ★★ and ★★★. Three hearts; a lost wave costs one and you replay it with three picks and another trinket. Topple the Mouse King on wave 10, then hold out in the endless parade. `?demo` watches it play itself; `?seed=N` fixes the shelf.
- **Evidence kept in the tests:** one test per trick and trinket; and across a hundred seeded parades: a bot that thinks ahead beats rule-of-thumb play, which beats random; taking away reordering or trinkets each costs a careful player dearly; no single toy is mandatory and none is a trap.
- **Future ideas:** a second trinket slot at ★★★, shelf re-rolls, daily seeded parades, a rival's ghost line to beat instead of mice.

### 10. Gift Chute (`toys/gift-chute`) — *Live (Vertical 2 — the contraption pivot)*
A build-and-run contraption puzzle on the workshop wall. Vertical 1 was an on-rails marble track on a coarse grid; it was replaced wholesale by real physics and free-form building.
- **Interaction:** drag parts out of the tray onto a fine peg grid (quarter-unit snap, 15° turns), tap one to turn, flip or bin it with the fixed button row, then press GO and watch. Parts slide to the nearest free spot as you drag; anything overlapping glows red and holds GO. Breadcrumb dots show where the last run went, and a `?` hint ghosts one known solution.
- **Simulation:** a small deterministic 2D rigid-body engine written for the toy (circles and convex polygons, warm-started sequential impulses, friction, restitution, conveyor surfaces, hinges with limits), stepped at 240 Hz with no libm calls in the step, so the native tests see bit-for-bit what the browser plays.
- **Parts:** planks, pegs, trampolines, conveyors, fans (blocked by walls), jack-in-the-boxes that punch along their lid, seesaws, snowballs, balloons, toppling nutcrackers and crates. Cargo is a round present, a square parcel that will not roll, or a glass bauble that shatters on a hard knock.
- **Loop:** ten levels, each introducing one idea and ending in an open toy-box finale. One star for the delivery, one for ringing every bell (anything that moves can ring one), one for staying on par. Cheaper and stranger solutions than the stored one are welcome.
- **Evidence kept in the tests:** engine regressions (tall stacks, seams between planks, heavy-on-light, tunnelling, repeatability), one behaviour test per part, and per level: the stored solution earns three stars, survives every part being jiggled a notch, and the empty board does not win. `examples/trace` and `examples/search` are the level-design tools (strobe picture of a layout; random-layout solver with a sturdiness score).
- **Future ideas:** ropes and pulleys, a candle-and-rocket fuse chain, balloons that pop on holly, a free-build sandbox with shareable layouts, and drag-to-rotate handles.

---

## In Progress

### 1. Snowball Siege — Gingerbread Forts (`toys/snowball-siege`) — *In Progress (six-fort campaign)*
- **Interaction:** drag back and release the catapult (or Arrows + Space) with a trajectory preview and landing marker whose precision is a per-fort setting; four ammo kinds, each with one tap-in-flight ability (Snowball: boost into a fast flat dart; Splitter: fan into shards, or burst on impact if left alone; Ornament Bomb: detonate; Icicle: dive straight down and shatter).
- **Simulation:** deterministic 120 Hz 2D rigid bodies (OBB blocks, capsule elves, circle shot) rendered in chunky low-poly 3D. Materials matter (gingerbread, ice, candy beams, marshmallow, fruitcake stone, rock); kegs chain; hung weights drop when their rope or the weight itself is hit; a chocked keg sleds down an ice slide. An elf that is knocked down is out (a captain's helmet buys one save), and riding a collapse down is a knock-out. The world is held between shots, so an attempt depends only on the shots fired; wind is constant on forts 1-3 and re-drawn per shot (and shown before aiming) on forts 4-6.
- **Campaign:** six forts, each built around one highlighted trick (kegs under the gate, the spire's top drum, the cave plug, the hanging weights, the keg slide's chock, the bunker lids), with par, a per-fort challenge and three stars.
- **Evidence kept in the tests:** whole-fort fuzzing (invariants, settle latency), a limited-information "honest" bot that only uses the on-screen aids (win rates tuned to roughly 90/75/70/50/50/40 % across the forts), one-shot-clear guards, recorded three-star plans that use each fort's trick, and gimmick achievability bands.
- **Future ideas:** bouncy candy-cane trampolines, moving targets, elf counter-fire, an endless/daily fort, per-fort leaderboards, ropes that swing instead of holding rigid.

