/*
 * scene.h: the scene of both engines, a gem over a floor. Its size and its colour are the player's health; it lights the floor,
 * which a wave crosses when an item is used. It stands for the engine's own drawing: nothing of it is needed to show a page.
 *
 * One shader for the whole screen, whose text is GLSL and Metal's language at once: each engine puts before it the few names
 * that differ. `at` goes from 0, 0 (the top left corner) to 1, 1.
 */
#define SCENE \
    "/* The gem is what 18 planes leave: a ray goes in by the last plane it meets from outside, out by the first from inside. */\n" \
    "bool gem(vec3 from, vec3 along, float size, OUT(float, near), OUT(float, rim), OUT(vec3, front), OUT(vec3, back)) {\n" \
    "  float far = 1e9, before = -1e9;\n" \
    "  near = -1e9;\n" \
    "  front = back = vec3(0.0);\n" \
    "  for (int i = 0; i < 18; i++) {\n" \
    "    float angle = 1.0471976 * float(i % 6), lean = float(i / 6) - 1.0;\n" \
    "    vec3 n = normalize(vec3(cos(angle), 0.75 * lean, sin(angle)));\n" \
    "    float slope = dot(n, along), t = (size * (lean == 0.0 ? 0.78 : 0.92) - dot(n, from)) / slope;\n" \
    "    if (slope < 0.0) {\n" \
    "      if (t > near) { before = near; near = t; front = n; } else before = max(before, t);\n" \
    "    } else if (t < far) { far = t; back = n; }\n" \
    "  }\n" \
    "  rim = 1.0 - smoothstep(0.0, 0.05, min(near - before, far - near));\n" \
    "  return near > 0.0 && near < far;\n" \
    "}\n" \
    "\n" \
    "/* Its light through and through: on the face the ray meets, on the one behind it, and along its edges. */\n" \
    "vec3 cut(vec3 along, vec3 front, vec3 back, float rim, vec3 sun, vec3 paint) {\n" \
    "  float lit = max(dot(front, sun), 0.0), through = max(dot(back, -sun), 0.0), glass = pow(max(1.0 + dot(front, along), 0.0), 3.0);\n" \
    "  float shine = pow(max(dot(reflect(along, front), sun), 0.0), 30.0);\n" \
    "  return paint * (0.16 + 0.55 * lit + 0.45 * through * through + 0.5 * glass + 0.45 * rim) + vec3(0.8 * shine + 0.12 * rim);\n" \
    "}\n" \
    "\n" \
    "/* game: the health from 0 to 1, the seconds since an item was used, the time. */\n" \
    "vec3 scene(vec2 at, vec2 screen, vec2 turn, vec3 game) {\n" \
    "  vec2 p = (at * 2.0 - 1.0) * vec2(screen.x / screen.y, -1.0) - vec2(0.35 * screen.x / screen.y - 0.1, 0.05);\n" \
    "  vec3 paint = mix(vec3(0.96, 0.60, 0.14), vec3(0.18, 0.83, 0.75), smoothstep(0.15, 0.45, game.x));\n" \
    "  float size = 0.72 + 0.5 * game.x + 0.02 * sin(game.z * mix(7.0, 2.0, game.x));\n" \
    "  vec3 from = vec3(0.0, 0.75, 6.0), along = normalize(vec3(p.x, p.y - 0.3, -2.4));\n" \
    "\n" \
    "  /* The gem is still, and all else turns around it. */\n" \
    "  vec2 c = cos(turn), s = sin(turn);\n" \
    "  mat3 turned = mat3(vec3(1, 0, 0), vec3(0, c.x, s.x), vec3(0, -s.x, c.x)) * mat3(vec3(c.y, 0, -s.y), vec3(0, 1, 0), vec3(s.y, 0, c.y));\n" \
    "  vec3 sun = normalize(vec3(0.5, 0.8, 0.6)) * turned, front, back;\n" \
    "  float near, rim;\n" \
    "\n" \
    "  vec3 color = mix(vec3(0.075, 0.09, 0.15), vec3(0.02, 0.025, 0.05), clamp(p.y * 0.6 + 0.4, 0.0, 1.0));\n" \
    "  color += paint * 0.10 * exp(-dot(p, p));\n" \
    "  if (along.y < -0.001) {\n" \
    "    float down = (-1.7 - from.y) / along.y;\n" \
    "    vec3 ground = from + along * down;\n" \
    "    float r = length(ground.xz), wave = (r - 0.6 - 4.0 * game.y) * 3.0;\n" \
    "    vec2 tile = abs(fract(ground.xz * 0.8) - 0.5), wide = fwidth(ground.xz * 0.8);\n" \
    "    float lines = max(smoothstep(0.5 - 1.5 * wide.x, 0.5, tile.x), smoothstep(0.5 - 1.5 * wide.y, 0.5, tile.y));\n" \
    "    vec3 here = vec3(0.03, 0.036, 0.062) + (0.05 + 0.25 * paint) * lines * exp(-0.12 * r);\n" \
    "    here += paint * (0.30 * exp(-0.55 * r * r) + 0.55 * exp(-wave * wave) * exp(-1.6 * game.y));\n" \
    "    vec3 up = vec3(along.x, -along.y, along.z);\n" \
    "    if (gem(ground * turned, up * turned, size, near, rim, front, back))\n" \
    "      here += 0.22 * exp(-0.5 * near) * cut(up * turned, front, back, rim, sun, paint);\n" \
    "    color = mix(color, here, exp(-0.004 * down * down));\n" \
    "  }\n" \
    "  if (gem(from * turned, along * turned, size, near, rim, front, back)) color = cut(along * turned, front, back, rim, sun, paint);\n" \
    "  /* Less than a step of an 8-bit colour, so that the dark does not show its steps. */\n" \
    "  return color + (fract(sin(dot(floor(at * screen), vec2(12.99, 78.23))) * 43758.5) - 0.5) / 255.0;\n" \
    "}\n"
