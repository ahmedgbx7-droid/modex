# engine-physics: demo scenes

Metres, seconds, kilograms, Y up. Fixed step 1/60 s: run **two steps per 30 fps frame**.
Module `engine_physics::demo`:

- `Cow::spawn(world, id, ground_point)`: asleep (perfectly still) until punched.
- `Arm::spawn(world, id, &cow)`, then `arm.update(world, &cow)` before **every** step
  from the start of the swing to the end of the scene (it also settles the fallen cow).
  Returns `true` once, when the punch lands.
- `Shelf::spawn(world, id, board_centre)`: three stacked jewels and a falling ring.

| Value | Cow | Jewels | Ring |
|---|---|---|---|
| mass (kg) | torso 8, head 2, legs 1 | 0.56, 0.44, 0.32 | 0.1 |
| friction | 0.8 | 0.8 | 0.4 |
| restitution | 0.1 | 0 | 0.7 |
| angular / linear damping | 0.8 / 0.1 | 0 / 0 | 1.0 / 0 |

Punch impulse: 32 N·s. These values pass the tests; they have not been judged on screen yet.
