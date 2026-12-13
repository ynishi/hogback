---
id: "01a26e38-1c76-74b6-b478-ba03dca222dc"
key: "REQ-6"
grounds: ["F-6"]
title: "The core depends inward only, the use cases write through ports after every check, and a refused call writes nothing"
---
- The rules live in one layer that knows no file, clock or random source; what a use case needs from outside is a port it declares.
- The direction of the dependencies is checked by a test.
- A use case decides nothing the domain decides.
- A writing use case checks everything before it writes anything; a refused call writes nothing.
- When one call writes several things and the store fails between them, nothing written refers to something missing, and the error says what was written.
- A change names the version it was decided on and is refused when the stored version differs.
- The periods an affair is placed in are named in the call; the core keeps no current period.
- Reading back returns what holds now, what it replaced and what happened, and writes nothing.
- The use cases run against an adapter held in memory.
