-- script.name=Terraces
-- script.description=Carve flat steps into hills above a chosen elevation. Lower ground stays untouched.
-- script.hideCmdLineParams=true
-- script.param.base.type=integer
-- script.param.base.displayName=Start height
-- script.param.base.default=70
-- script.param.base.pick=height>
-- script.param.step.type=integer
-- script.param.step.displayName=Step height
-- script.param.step.default=4

local map, p = massif.map, massif.params
assert(p.step > 0, "Step height must be positive.")
local count = 0

for x0, z0, x1, z1 in map:tiles() do
    local h = map:get("height", x0, z0, x1, z1)
    local before = count
    for i = 1, #h do
        local y = h[i]
        if y and y > p.base then
            local level = p.base + math.floor((y - p.base) / p.step) * p.step
            if level < y then
                h[i] = level
                count += 1
            end
        end
    end
    if count > before then map:set("height", x0, z0, x1, z1, h) end
end
print("Terraced " .. count .. " columns.")
