-- script.name=Plant forest
-- script.description=Paint a tree layer on dry ground. Use Grow trees and save a new species to include your own trees.
-- script.hideCmdLineParams=true
-- script.param.tree.type=species
-- script.param.tree.displayName=Tree species
-- script.param.tree.default=oak
-- script.param.coverage.type=float
-- script.param.coverage.displayName=Coverage
-- script.param.coverage.min=0
-- script.param.coverage.max=1
-- script.param.coverage.default=0.75
-- script.param.low.type=integer
-- script.param.low.displayName=Min height above sea
-- script.param.low.default=1
-- script.param.low.pick=relative_height>=
-- script.param.high.type=integer
-- script.param.high.displayName=Max height above sea
-- script.param.high.default=100
-- script.param.high.pick=relative_height<=
-- script.param.replace.type=boolean
-- script.param.replace.displayName=Replace existing trees
-- script.param.replace.default=false

local map, p = massif.map, massif.params
assert(p.low <= p.high, "Minimum height must not exceed maximum height.")
local sea = map.sea_level
local layer, total = nil, 0

-- Paint eligible columns. Massif handles tree variants, spacing and density.
for x0, z0, x1, z1 in map:tiles() do
    local h = map:get("height", x0, z0, x1, z1)
    local water = map:get("water", x0, z0, x1, z1)
    local trees = map:get("trees", x0, z0, x1, z1)
    local before = total
    for i = 1, #h do
        local y = h[i]
        if y and y >= sea + p.low and y <= sea + p.high
            and (not water[i] or water[i] <= y)
            and (p.replace or trees[i] == 0) then
            local x = x0 + (i - 1) % h.width
            local z = z0 + math.floor((i - 1) / h.width)
            if p.coverage >= 1 or (p.coverage > 0 and math.noise(x / 32, z / 32, 0.3) * 0.5 + 0.5 < p.coverage) then
                layer = layer or map:tree_layer(p.tree)
                if trees[i] ~= layer.id then
                    trees[i] = layer.id
                    total += 1
                end
            end
        end
    end
    if total > before then map:set("trees", x0, z0, x1, z1, trees) end
end
print("Tree layer painted on " .. total .. " columns.")
