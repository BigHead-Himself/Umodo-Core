# Doos of the prototype

The daemon of Gate 2 (`crates/umodo-daemon`) runs these from its menu.

A doo declares its inputs and outputs in a block of comment lines after a line `umodo doo`; the rest of the block is YAML. Any comment marker works (`#`, `//`, `;`, `--`, `::`, `rem`). The doo gets its inputs as one JSON object on standard input, and each one also as an environment variable `UMODO_IN_<NAME>`. It answers with one JSON object on standard output; a doo with one output may print just its value.

- `upper.py`: text in, the same text in capitals out.
- `today.py`: a date format in, today's date out.
