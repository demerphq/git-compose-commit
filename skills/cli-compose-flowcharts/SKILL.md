---
name: cli-compose-flowcharts
description: Illustrate linear or branching processes with text flowcharts.
metadata:
  version: "1"
---

# Flowcharts

Use a flowchart when a process is clearer as a diagram. Linear chains use
--hflow-chart or --vflow-chart. For branching graphs use --flow-chart and
define nodes and edges. Branching flowcharts require Graphviz's dot command.
Check the diagram's width and alignment. See cli-compose-text
--help=flowcharts for syntax and examples. The same options work with the
Git wrapper.
