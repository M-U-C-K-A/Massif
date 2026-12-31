-- script.name=Sand belt
-- script.description=Paint sand in an elevation band around sea level, including inland flats.
-- script.hideCmdLineParams=true
-- script.param.above.type=integer
-- script.param.above.displayName=Blocks above sea level
-- script.param.above.default=3
-- script.param.below.type=integer
-- script.param.below.displayName=Blocks below sea level
-- script.param.below.default=2

local map, p = massif.map, massif.params
assert(p.above >= 0 and p.below >= 0, "Enter non-negative distances.")
local sand = map:terrain_id("Sand")
local low, high = map.sea_level - p.below, map.sea_level + p.above
local count = 0

for x0, z0, x1, z1 in map:tiles() do
    local h = map:get("height", x0, z0, x1, z1)
    local terrain = map:get("terrain", x0, z0, x1, z1)
    local before = count
    for i = 1, #h do
        local y = h[i]
        if y and y >= low and y <= high and terrain[i] ~= sand then
            terrain[i] = sand
            count += 1
        end
    end
    if count > before then map:set("terrain", x0, z0, x1, z1, terrain) end
end
print("Added sand to " .. count .. " columns.")
