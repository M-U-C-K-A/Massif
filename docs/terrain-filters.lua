-- script.name=Terrain filters
-- script.description=Mark high ground in blue and steep slopes in red using the annotations layer. Red takes priority where both match.
-- script.hideCmdLineParams=true
-- script.param.line.type=integer
-- script.param.line.displayName=Snow line
-- script.param.line.default=80
-- script.param.line.pick=height>=
-- script.param.angle.type=float
-- script.param.angle.displayName=Steep slopes
-- script.param.angle.min=0
-- script.param.angle.max=90
-- script.param.angle.default=40
-- script.param.angle.pick=slope>

local map, p = massif.map, massif.params
for x,z,a,b in map:tiles() do
    local heights = map:get("height", x,z,a,b)
    local slopes = map:get("slope", x,z,a,b)
    local marks = map:get("annotations", x,z,a,b)
    preview_color = BLUE
    for i = 1, #marks do
        if heights[i] >= p.line and slopes[i] <= p.angle then marks[i] = 11 end
    end
    map:set("annotations", x,z,a,b,marks)
    preview_color = RED
    for i = 1, #marks do
        if slopes[i] > p.angle then marks[i] = 14 end
    end
    map:set("annotations", x,z,a,b,marks)
end
print("Preview the overlay before applying the annotations.")
