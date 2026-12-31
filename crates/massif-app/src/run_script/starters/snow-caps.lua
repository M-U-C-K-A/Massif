-- script.name=Snow caps
-- script.description=Paint snow on peaks at or above the snow line.
-- script.hideCmdLineParams=true
-- script.param.height.type=integer
-- script.param.height.displayName=Snow line
-- script.param.height.default=90
-- script.param.height.pick=height>=

local map = massif.map
local snow = map:terrain_id("Snow")
local line = massif.params.height
local count = 0

for x0, z0, x1, z1 in map:tiles() do
    local h = map:get("height", x0, z0, x1, z1)
    local terrain = map:get("terrain", x0, z0, x1, z1)
    local before = count
    for i = 1, #h do
        if h[i] and h[i] >= line and terrain[i] ~= snow then
            terrain[i] = snow
            count += 1
        end
    end
    if count > before then map:set("terrain", x0, z0, x1, z1, terrain) end
end
print("Added snow to " .. count .. " columns.")
