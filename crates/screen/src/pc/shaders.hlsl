// Turns the captured screen into what a video encoder takes: smaller, without
// HDR, as brightness and colour planes. And looks for changes.

cbuffer Values : register(b0) {
    float2 scale;  // captured pixels per pixel of the result
    uint2 source;  // size of the captured screen
    uint2 size;    // size of the result
    float white;   // how bright white is in the captured numbers; 0 if they are ordinary sRGB
    float unused;
};
Texture2D<float4> image : register(t0);
SamplerState between : register(s0);

// One triangle that covers everything.
float4 whole(uint id : SV_VertexID) : SV_Position {
    return float4(id == 1 ? 3 : -1, id == 2 ? -3 : 1, 0, 1);
}

// The colour as an ordinary screen shows it.
float3 ordinary(float3 c) {
    if (white == 0) return c;
    // Everything up to white stays exactly as it is.
    c = min(max(c / white, 0), 1000);
    float peak = max(c.r, max(c.g, c.b));
    // Brighter parts keep their hue and fade slowly into white.
    if (peak > 1) c = lerp(c / peak, 1, 1 - 1 / (1 + 0.05 * (peak - 1)));
    return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(c, 1 / 2.4) - 0.055;
}

// The average over exactly the area that a pixel of the result covers. This keeps small text readable.
float4 smaller(float4 at : SV_Position) : SV_Target {
    float2 from = floor(at.xy) * scale;
    float2 to = min(from + scale, source);
    float4 sum = 0;
    for (uint y = uint(from.y); y < to.y; y++) {
        float high = min(y + 1, to.y) - max(y, from.y);
        for (uint x = uint(from.x); x < to.x; x++) {
            float wide = min(x + 1, to.x) - max(x, from.x);
            sum += float4(ordinary(image.Load(int3(x, y, 0)).rgb), 1) * (high * wide);
        }
    }
    return sum / sum.a;
}

static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

float brightness(float4 at : SV_Position) : SV_Target {
    return (16 + 219 * dot(image.Load(int3(at.xy, 0)).rgb, LUMA)) / 255;
}

// One value for 2 x 2 pixels. It belongs to the left edge of them, in the middle of the two lines.
float2 colour(float4 at : SV_Position) : SV_Target {
    float2 corner = floor(at.xy) * 2;
    float3 c = (image.SampleLevel(between, (corner + float2(0, 1)) / size, 0).rgb
              + image.SampleLevel(between, (corner + float2(1, 1)) / size, 0).rgb) / 2;
    float y = dot(c, LUMA);
    return (128 + 224 * float2((c.b - y) / 1.8556, (c.r - y) / 1.5748)) / 255;
}

float3 pixel(uint x, uint y) {
    return image.Load(int3(min(x, size.x - 1), min(y, size.y - 1), 0)).rgb;
}

// For every block: a number that differs if any pixel differs, and how much detail
// there is for a fine and for a coarse picture. The meaning is in budget.rs.
uint2 look(float4 at : SV_Position) : SV_Target {
    uint2 start = uint2(at.xy) * BLOCK;
    uint2 end = min(start + BLOCK, size);
    uint print = 1;
    float2 detail = 0;
    for (uint y = start.y; y < end.y; y++) {
        float3 here = pixel(start.x, y);
        for (uint x = start.x; x < end.x; x++) {
            uint3 bits = uint3(here * 1023 + 0.5);
            print = (print ^ (bits.r | bits.g << 10 | bits.b << 20)) * 0x9E3779B1;
            print ^= print >> 15;
            float3 right = pixel(x + 1, y);
            float level = dot(here, LUMA);
            float step = 219 * (abs(level - dot(right, LUMA)) + abs(level - dot(pixel(x, y + 1), LUMA)));
            detail += log2(1 + step / float2(FINE_STEP, COARSE_STEP));
            here = right;
        }
    }
    uint2 packed = uint2(detail * 8 + 0.5);
    return uint2(print, packed.x | packed.y << 16);
}

// How bright a line of pixels is within its block. The meaning is in motion.rs.
float lines(float4 at : SV_Position) : SV_Target {
    uint2 line_and_column = uint2(at.xy);
    float sum = 0;
    for (uint x = 0; x < BLOCK; x++) {
        sum += dot(pixel(line_and_column.y * BLOCK + x, line_and_column.x), LUMA);
    }
    return sum / BLOCK;
}
