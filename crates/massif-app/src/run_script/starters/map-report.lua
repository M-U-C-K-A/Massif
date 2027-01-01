-- script.name=Map report
-- script.description=Read the current dimension's elevation range and share of land above sea level.
-- script.hideCmdLineParams=true

local map = massif.map
local sea = map.sea_level
local low, high = math.huge, -math.huge
local land, total = 0, 0

for x0, z0, x1, z1 in map:tiles() do
    local heights = map:get("height", x0, z0, x1, z1)
    for i = 1, #heights do
        local y = heights[i]
        if y then
            low, high = math.min(low, y), math.max(high, y)
            total += 1
            if y > sea then land += 1 end
        end
    end
end

print(map.name .. " · Sea level " .. sea)
if total > 0 then
    print(string.format("Elevation %.1f to %.1f", low, high))
    print(string.format("%.1f%% above sea level across %d columns", 100 * land / total, total))
else
    print("No terrain in this dimension.")
end
