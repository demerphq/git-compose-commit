---
name: cli-compose-bubbles
description: Add optional speech or thought bubbles to composed text.
metadata:
  version: "1"
---

# Bubbles

Use a bubble only when the user or context welcomes a whimsical touch. Pass
--bubble 'Hello there!' for a phrase with defaults and random choices, or
specify speaker, style, placement, and phrase clauses. Configure the choices
explicitly when output must be repeatable. Speakers include a cow, cat, dog,
robot, owl, dragon, penguin, duck, ghost, and stick figure. For an optional
original joke, --fortune=1 through --fortune=6 selects one; --fortune=random
uses the same seed as bubble choices. See cli-compose-text --help=bubbles.
