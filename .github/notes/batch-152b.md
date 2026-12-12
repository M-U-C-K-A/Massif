**A Workshop composite follows its update at once**

A composite copied from a Workshop package, such as the Caldera, now follows the package as soon as it is updated in the Workshop, while the graph is open: before, it only followed on the next opening of the graph, so that a Caldera at Size 1 kept its old, smaller size after updating to Caldera 1.1.0. The update is counted with the nodes updated and undone with them.

**The Workshop tells of updates sooner**

The dot on the Workshop button, which says an installed package has an update, now shows within the hour of the update's release: Massif checks the Workshop when it starts if it has not for an hour (it waited a day) and every six hours while it stays open.

**Volcano 4: as tall as asked**

New Volcano nodes have a Height, how high the summit rises over the plain around it, up to well over the terrain's height range, so that a stratovolcano can stand as tall as wanted. Base is now called Ground level and says what it does, raise or lower the whole volcano; Size alone sets how wide its foot is. The collapsed caldera is gone from new Volcanos, the Caldera composite making calderas; graphs set to one keep their Volcano.

**The graph in its own unit, never blocks**

In Node Properties, on the nodes' pictures and in the viewer's legend, the graph's lengths and heights now read in one unit on every axis: the terrain is 10 wide, and a height of 1 is a tenth of its side. Dunes 140 blocks apart on a terrain of 4,096 read 0.34, and points placed on the terrain read from 0 to 10 across. What is stored does not change, and true ratios, such as a Caldera's Size or a crater's share of its volcano, stay ratios.
