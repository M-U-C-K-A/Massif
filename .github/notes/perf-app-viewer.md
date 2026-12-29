**The Generator Viewer holds less memory**

Once a terrain is shown in 3D, Massif keeps in memory only its heights: its colours, light, water and layers of rock are on the graphics card, and no longer held a second time beside it. At 8K this was several hundred megabytes. The terrain is also made ready for the viewer on every core of the processor, and turning smooth edges on or off no longer sends it to the card again. It looks exactly the same.
