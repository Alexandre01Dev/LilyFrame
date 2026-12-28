// ---- WebGL 1 and 2 (registry.khronos.org/webgl/specs/latest): the Web IDL surface over the bridge's front end in
// Rust (src/webgl/front.rs), reached through one native, `webgl(context, op, ...args)`. Compiled the first time a page
// asks for a WebGL context or reaches one of its globals (0864-canvas.js: webglSetup), never before: a page without
// WebGL pays nothing for it. This script converts arguments as Web IDL says (numbers, objects of this context, views)
// and keeps the objects' wrappers; every check of a value against the state (enums, sizes, bounds, objects' kinds and
// lives, memory) is native, as are the objects themselves, by ids of their context. Pixels go to the canvas's element
// as a 2D context's do (takeCanvases), at most once a call and only when drawn into. ----
(function webglSetup(deps) {
  'use strict';
  const { native, fail, changed, imageSource, svgAtItsSize, imageDataOf, sizeOf, inPage, queueTask, fireEvent, Event } = deps;
  const OP = Object.create(null);
  native(0, 0).forEach((name, i) => { OP[name] = i; });
  const FOREIGN = 0xFFFFFFFF; // an object of another context: INVALID_OPERATION natively
  const ILLEGAL = 'Illegal constructor';

  // Private slots: a class's private field put on objects made here (a constructor that returns its argument), out of
  // the page's reach, read fast.
  class Stamp { constructor(o) { return o; } }
  class Slot extends Stamp {
    #v;
    constructor(o, v) { super(o); this.#v = v; }
    static of(o) { return o !== null && typeof o === 'object' && #v in o ? o.#v : undefined; }
  }
  const token = Symbol('webgl');

  // ---- Web IDL conversions. ----
  const need = (n, count, what) => {
    if (n < count) throw new TypeError(`${what}: ${count} argument${count > 1 ? 's' : ''} required, but only ${n} present.`);
  };
  const ll = (v) => { v = +v; return Number.isFinite(v) ? Math.trunc(v) : 0; }; // long long (GLintptr, GLsizeiptr, GLint64)
  // unsigned long long (an array's start: srcOffset, dstOffset): modulo 2^64 as Web IDL converts it, never 2^32 as `>>> 0`
  // would (2^32 + 5 is a start past any array, refused, not 5); a negative one is past any array too.
  const ull = (v) => { v = +v; if (!Number.isFinite(v)) return 0; v = Math.trunc(v); return v - 18446744073709551616 * Math.floor(v / 18446744073709551616); };
  const isView = ArrayBuffer.isView;
  const isBuffer = (v) => v instanceof ArrayBuffer || (typeof SharedArrayBuffer === 'function' && v instanceof SharedArrayBuffer);
  const elemSize = (v) => (v instanceof DataView ? 1 : v.BYTES_PER_ELEMENT || 1);
  function viewArg(v, what, i, nullable) {
    if (v === null || v === undefined) {
      if (nullable) return null;
      throw new TypeError(`${what}: parameter ${i} is not of type 'ArrayBufferView'.`);
    }
    if (!isView(v)) throw new TypeError(`${what}: parameter ${i} is not of type 'ArrayBufferView'.`);
    return v;
  }
  function f32(v, what, i) {
    if (v instanceof Float32Array) return v;
    if (v !== null && typeof v === 'object' && typeof v[Symbol.iterator] === 'function') return new Float32Array(Array.from(v, Number)); // (another view: a sequence, as Web IDL's union takes it)
    throw new TypeError(`${what}: parameter ${i} is not of type 'Float32Array'.`);
  }
  function i32(v, what, i) {
    if (v instanceof Int32Array) return v;
    if (v !== null && typeof v === 'object' && typeof v[Symbol.iterator] === 'function') return new Int32Array(Array.from(v, (x) => x | 0)); // (another view: a sequence, as Web IDL's union takes it)
    throw new TypeError(`${what}: parameter ${i} is not of type 'Int32Array'.`);
  }
  function u32(v, what, i) {
    if (v instanceof Uint32Array) return v;
    if (v !== null && typeof v === 'object' && typeof v[Symbol.iterator] === 'function') return new Uint32Array(Array.from(v, (x) => x >>> 0)); // (another view: a sequence, as Web IDL's union takes it)
    throw new TypeError(`${what}: parameter ${i} is not of type 'Uint32Array'.`);
  }
  function sequence(v, what, i, map) {
    if (v === null || typeof v !== 'object' || typeof v[Symbol.iterator] !== 'function') throw new TypeError(`${what}: parameter ${i} is not iterable.`);
    return Array.from(v, map);
  }

  // ---- The objects (WebGLObject's subclasses): a wrapper for a native id of one context. ----
  class WebGLObject {
    constructor() { throw new TypeError(ILLEGAL); }
    get label() { const o = Slot.of(this); if (!o || !o.kind) throw new TypeError('Illegal invocation'); return o.label; }
    set label(v) { const o = Slot.of(this); if (!o || !o.kind) throw new TypeError('Illegal invocation'); o.label = String(v); }
  }
  const objectClass = (name) => {
    const c = { [name]: class extends WebGLObject { constructor() { throw new TypeError(ILLEGAL); } } }[name];
    return c;
  };
  const WebGLBuffer = objectClass('WebGLBuffer');
  const WebGLTexture = objectClass('WebGLTexture');
  const WebGLRenderbuffer = objectClass('WebGLRenderbuffer');
  const WebGLFramebuffer = objectClass('WebGLFramebuffer');
  const WebGLProgram = objectClass('WebGLProgram');
  const WebGLShader = objectClass('WebGLShader');
  const WebGLVertexArrayObject = objectClass('WebGLVertexArrayObject');
  const WebGLVertexArrayObjectOES = objectClass('WebGLVertexArrayObjectOES');
  const WebGLSampler = objectClass('WebGLSampler');
  const WebGLQuery = objectClass('WebGLQuery');
  const WebGLTransformFeedback = objectClass('WebGLTransformFeedback');
  const WebGLSync = objectClass('WebGLSync');
  // The native kinds (front.rs: kind_of).
  const K = { buffer: 1, texture: 2, renderbuffer: 3, framebuffer: 4, program: 5, vertexShader: 6, fragmentShader: 7, vao: 8, sampler: 9, query: 10, tf: 11, sync: 12 };
  const classOfKind = [null, WebGLBuffer, WebGLTexture, WebGLRenderbuffer, WebGLFramebuffer, WebGLProgram, WebGLShader, WebGLShader,
    WebGLVertexArrayObject, WebGLSampler, WebGLQuery, WebGLTransformFeedback, WebGLSync];

  class WebGLUniformLocation { constructor() { throw new TypeError(ILLEGAL); } }
  class WebGLActiveInfo {
    constructor() { throw new TypeError(ILLEGAL); }
    get size() { return infoOf(this).size; }
    get type() { return infoOf(this).type; }
    get name() { return infoOf(this).name; }
  }
  const infoOf = (o) => { const v = Slot.of(o); if (!v || !v.info) throw new TypeError('Illegal invocation'); return v; };
  class WebGLShaderPrecisionFormat {
    constructor() { throw new TypeError(ILLEGAL); }
    get rangeMin() { return infoOf(this).rangeMin; }
    get rangeMax() { return infoOf(this).rangeMax; }
    get precision() { return infoOf(this).precision; }
  }
  const make = (cls, v) => { const o = Object.create(cls.prototype); new Slot(o, v); return o; };

  // Objects collected without being deleted: deleted then, as a browser's are. But not one the context still uses, which a
  // browser's holds (`gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())`: the page never names it again, and every call
  // about it failed from the first collection on): it is asked for again now and then (`letGo`).
  const registry = typeof FinalizationRegistry === 'function' ? new FinalizationRegistry((v) => {
    const st = v.st;
    // (an object of before a loss is gone with it: its id is no longer the context's)
    if (st.lost || st.destroyed || v.gen !== st.gen) return;
    const known = st.objs.get(v.id);
    // (Named again since, `objectOf`.)
    if (known && known.v === v && known.ref.deref() !== undefined) return;
    if (v.deleted || native(st.id, OP.deleteObject, v.kind, v.id, 1) !== false) st.objs.delete(v.id);
    else st.unnamed.add(v);
  }) : null;
  function letGo(st) {
    for (const v of st.unnamed) {
      if (native(st.id, OP.deleteObject, v.kind, v.id, 1) === false) continue;
      st.unnamed.delete(v);
      st.objs.delete(v.id);
    }
  }
  // Contexts collected (their canvas with them): their buffers and objects freed.
  const contextRegistry = typeof FinalizationRegistry === 'function' ? new FinalizationRegistry((st) => destroy(st)) : null;

  function created(st, cls, kind, id) {
    if (id === null || id === undefined) return null;
    const v = { st, id, kind, cls, deleted: false, label: '', gen: st.gen };
    return named(st, v);
  }
  function named(st, v) {
    const o = make(v.cls, v);
    st.objs.set(v.id, { __proto__: null, ref: new WeakRef(o), v });
    if (registry) registry.register(o, v);
    return o;
  }
  // The wrapper of a native id (getParameter's bindings), null when none; one collected while the context uses the object
  // is made again.
  function objectOf(st, id) {
    if (!id) return null;
    const known = st.objs.get(id);
    if (!known) return null;
    const o = known.ref.deref();
    if (o !== undefined) return o;
    st.unnamed.delete(known.v);
    return named(st, known.v);
  }
  // An object argument's id: 0 for null, FOREIGN for another context's; a TypeError for anything else.
  function idOf(st, v, cls, what, i) {
    if (v === null || v === undefined) return 0;
    const o = Slot.of(v);
    if (!o || o.cls !== cls) {
      if (!(cls === WebGLVertexArrayObject && o && o.cls === WebGLVertexArrayObjectOES)) throw new TypeError(`${what}: parameter ${i} is not of type '${cls.name}'.`);
    }
    return o.st === st ? o.id : FOREIGN;
  }
  function shaderId(st, v, what, i) {
    if (v === null || v === undefined) return 0;
    const o = Slot.of(v);
    if (!o || o.cls !== WebGLShader) throw new TypeError(`${what}: parameter ${i} is not of type 'WebGLShader'.`);
    return o.st === st ? o.id : FOREIGN;
  }
  // An object argument that may not be null (Web IDL: a TypeError).
  function requiredId(st, v, cls, what, i) {
    if (v === null || v === undefined) throw new TypeError(`${what}: parameter ${i} is not of type '${cls.name}'.`);
    return idOf(st, v, cls, what, i);
  }

  // ---- Constants (WebGLRenderingContextBase, WebGL2RenderingContextBase). ----
  const ONE_CONSTANTS = `DEPTH_BUFFER_BIT 100 STENCIL_BUFFER_BIT 400 COLOR_BUFFER_BIT 4000 POINTS 0 LINES 1 LINE_LOOP 2 LINE_STRIP 3
    TRIANGLES 4 TRIANGLE_STRIP 5 TRIANGLE_FAN 6 ZERO 0 ONE 1 SRC_COLOR 300 ONE_MINUS_SRC_COLOR 301 SRC_ALPHA 302
    ONE_MINUS_SRC_ALPHA 303 DST_ALPHA 304 ONE_MINUS_DST_ALPHA 305 DST_COLOR 306 ONE_MINUS_DST_COLOR 307 SRC_ALPHA_SATURATE 308
    FUNC_ADD 8006 BLEND_EQUATION 8009 BLEND_EQUATION_RGB 8009 BLEND_EQUATION_ALPHA 883D FUNC_SUBTRACT 800A
    FUNC_REVERSE_SUBTRACT 800B BLEND_DST_RGB 80C8 BLEND_SRC_RGB 80C9 BLEND_DST_ALPHA 80CA BLEND_SRC_ALPHA 80CB
    CONSTANT_COLOR 8001 ONE_MINUS_CONSTANT_COLOR 8002 CONSTANT_ALPHA 8003 ONE_MINUS_CONSTANT_ALPHA 8004 BLEND_COLOR 8005
    ARRAY_BUFFER 8892 ELEMENT_ARRAY_BUFFER 8893 ARRAY_BUFFER_BINDING 8894 ELEMENT_ARRAY_BUFFER_BINDING 8895 STREAM_DRAW 88E0
    STATIC_DRAW 88E4 DYNAMIC_DRAW 88E8 BUFFER_SIZE 8764 BUFFER_USAGE 8765 CURRENT_VERTEX_ATTRIB 8626 FRONT 404 BACK 405
    FRONT_AND_BACK 408 CULL_FACE B44 BLEND BE2 DITHER BD0 STENCIL_TEST B90 DEPTH_TEST B71 SCISSOR_TEST C11
    POLYGON_OFFSET_FILL 8037 SAMPLE_ALPHA_TO_COVERAGE 809E SAMPLE_COVERAGE 80A0 NO_ERROR 0 INVALID_ENUM 500 INVALID_VALUE 501
    INVALID_OPERATION 502 OUT_OF_MEMORY 505 CW 900 CCW 901 LINE_WIDTH B21 ALIASED_POINT_SIZE_RANGE 846D
    ALIASED_LINE_WIDTH_RANGE 846E CULL_FACE_MODE B45 FRONT_FACE B46 DEPTH_RANGE B70 DEPTH_WRITEMASK B72 DEPTH_CLEAR_VALUE B73
    DEPTH_FUNC B74 STENCIL_CLEAR_VALUE B91 STENCIL_FUNC B92 STENCIL_FAIL B94 STENCIL_PASS_DEPTH_FAIL B95
    STENCIL_PASS_DEPTH_PASS B96 STENCIL_REF B97 STENCIL_VALUE_MASK B93 STENCIL_WRITEMASK B98 STENCIL_BACK_FUNC 8800
    STENCIL_BACK_FAIL 8801 STENCIL_BACK_PASS_DEPTH_FAIL 8802 STENCIL_BACK_PASS_DEPTH_PASS 8803 STENCIL_BACK_REF 8CA3
    STENCIL_BACK_VALUE_MASK 8CA4 STENCIL_BACK_WRITEMASK 8CA5 VIEWPORT BA2 SCISSOR_BOX C10 COLOR_CLEAR_VALUE C22
    COLOR_WRITEMASK C23 UNPACK_ALIGNMENT CF5 PACK_ALIGNMENT D05 MAX_TEXTURE_SIZE D33 MAX_VIEWPORT_DIMS D3A SUBPIXEL_BITS D50
    RED_BITS D52 GREEN_BITS D53 BLUE_BITS D54 ALPHA_BITS D55 DEPTH_BITS D56 STENCIL_BITS D57 POLYGON_OFFSET_UNITS 2A00
    POLYGON_OFFSET_FACTOR 8038 TEXTURE_BINDING_2D 8069 SAMPLE_BUFFERS 80A8 SAMPLES 80A9 SAMPLE_COVERAGE_VALUE 80AA
    SAMPLE_COVERAGE_INVERT 80AB COMPRESSED_TEXTURE_FORMATS 86A3 DONT_CARE 1100 FASTEST 1101 NICEST 1102
    GENERATE_MIPMAP_HINT 8192 BYTE 1400 UNSIGNED_BYTE 1401 SHORT 1402 UNSIGNED_SHORT 1403 INT 1404 UNSIGNED_INT 1405 FLOAT 1406
    DEPTH_COMPONENT 1902 ALPHA 1906 RGB 1907 RGBA 1908 LUMINANCE 1909 LUMINANCE_ALPHA 190A UNSIGNED_SHORT_4_4_4_4 8033
    UNSIGNED_SHORT_5_5_5_1 8034 UNSIGNED_SHORT_5_6_5 8363 FRAGMENT_SHADER 8B30 VERTEX_SHADER 8B31 MAX_VERTEX_ATTRIBS 8869
    MAX_VERTEX_UNIFORM_VECTORS 8DFB MAX_VARYING_VECTORS 8DFC MAX_COMBINED_TEXTURE_IMAGE_UNITS 8B4D
    MAX_VERTEX_TEXTURE_IMAGE_UNITS 8B4C MAX_TEXTURE_IMAGE_UNITS 8872 MAX_FRAGMENT_UNIFORM_VECTORS 8DFD SHADER_TYPE 8B4F
    DELETE_STATUS 8B80 LINK_STATUS 8B82 VALIDATE_STATUS 8B83 ATTACHED_SHADERS 8B85 ACTIVE_UNIFORMS 8B86 ACTIVE_ATTRIBUTES 8B89
    SHADING_LANGUAGE_VERSION 8B8C CURRENT_PROGRAM 8B8D NEVER 200 LESS 201 EQUAL 202 LEQUAL 203 GREATER 204 NOTEQUAL 205
    GEQUAL 206 ALWAYS 207 KEEP 1E00 REPLACE 1E01 INCR 1E02 DECR 1E03 INVERT 150A INCR_WRAP 8507 DECR_WRAP 8508 VENDOR 1F00
    RENDERER 1F01 VERSION 1F02 NEAREST 2600 LINEAR 2601 NEAREST_MIPMAP_NEAREST 2700 LINEAR_MIPMAP_NEAREST 2701
    NEAREST_MIPMAP_LINEAR 2702 LINEAR_MIPMAP_LINEAR 2703 TEXTURE_MAG_FILTER 2800 TEXTURE_MIN_FILTER 2801 TEXTURE_WRAP_S 2802
    TEXTURE_WRAP_T 2803 TEXTURE_2D DE1 TEXTURE 1702 TEXTURE_CUBE_MAP 8513 TEXTURE_BINDING_CUBE_MAP 8514
    TEXTURE_CUBE_MAP_POSITIVE_X 8515 TEXTURE_CUBE_MAP_NEGATIVE_X 8516 TEXTURE_CUBE_MAP_POSITIVE_Y 8517
    TEXTURE_CUBE_MAP_NEGATIVE_Y 8518 TEXTURE_CUBE_MAP_POSITIVE_Z 8519 TEXTURE_CUBE_MAP_NEGATIVE_Z 851A
    MAX_CUBE_MAP_TEXTURE_SIZE 851C ACTIVE_TEXTURE 84E0 REPEAT 2901 CLAMP_TO_EDGE 812F MIRRORED_REPEAT 8370 FLOAT_VEC2 8B50
    FLOAT_VEC3 8B51 FLOAT_VEC4 8B52 INT_VEC2 8B53 INT_VEC3 8B54 INT_VEC4 8B55 BOOL 8B56 BOOL_VEC2 8B57 BOOL_VEC3 8B58
    BOOL_VEC4 8B59 FLOAT_MAT2 8B5A FLOAT_MAT3 8B5B FLOAT_MAT4 8B5C SAMPLER_2D 8B5E SAMPLER_CUBE 8B60
    VERTEX_ATTRIB_ARRAY_ENABLED 8622 VERTEX_ATTRIB_ARRAY_SIZE 8623 VERTEX_ATTRIB_ARRAY_STRIDE 8624 VERTEX_ATTRIB_ARRAY_TYPE 8625
    VERTEX_ATTRIB_ARRAY_NORMALIZED 886A VERTEX_ATTRIB_ARRAY_POINTER 8645 VERTEX_ATTRIB_ARRAY_BUFFER_BINDING 889F
    IMPLEMENTATION_COLOR_READ_TYPE 8B9A IMPLEMENTATION_COLOR_READ_FORMAT 8B9B COMPILE_STATUS 8B81 LOW_FLOAT 8DF0
    MEDIUM_FLOAT 8DF1 HIGH_FLOAT 8DF2 LOW_INT 8DF3 MEDIUM_INT 8DF4 HIGH_INT 8DF5 FRAMEBUFFER 8D40 RENDERBUFFER 8D41 RGBA4 8056
    RGB5_A1 8057 RGB565 8D62 DEPTH_COMPONENT16 81A5 STENCIL_INDEX8 8D48 DEPTH_STENCIL 84F9 RENDERBUFFER_WIDTH 8D42
    RENDERBUFFER_HEIGHT 8D43 RENDERBUFFER_INTERNAL_FORMAT 8D44 RENDERBUFFER_RED_SIZE 8D50 RENDERBUFFER_GREEN_SIZE 8D51
    RENDERBUFFER_BLUE_SIZE 8D52 RENDERBUFFER_ALPHA_SIZE 8D53 RENDERBUFFER_DEPTH_SIZE 8D54 RENDERBUFFER_STENCIL_SIZE 8D55
    FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE 8CD0 FRAMEBUFFER_ATTACHMENT_OBJECT_NAME 8CD1 FRAMEBUFFER_ATTACHMENT_TEXTURE_LEVEL 8CD2
    FRAMEBUFFER_ATTACHMENT_TEXTURE_CUBE_MAP_FACE 8CD3 COLOR_ATTACHMENT0 8CE0 DEPTH_ATTACHMENT 8D00 STENCIL_ATTACHMENT 8D20
    DEPTH_STENCIL_ATTACHMENT 821A NONE 0 FRAMEBUFFER_COMPLETE 8CD5 FRAMEBUFFER_INCOMPLETE_ATTACHMENT 8CD6
    FRAMEBUFFER_INCOMPLETE_MISSING_ATTACHMENT 8CD7 FRAMEBUFFER_INCOMPLETE_DIMENSIONS 8CD9 FRAMEBUFFER_UNSUPPORTED 8CDD
    FRAMEBUFFER_BINDING 8CA6 RENDERBUFFER_BINDING 8CA7 MAX_RENDERBUFFER_SIZE 84E8 INVALID_FRAMEBUFFER_OPERATION 506
    UNPACK_FLIP_Y_WEBGL 9240 UNPACK_PREMULTIPLY_ALPHA_WEBGL 9241 CONTEXT_LOST_WEBGL 9242 UNPACK_COLORSPACE_CONVERSION_WEBGL 9243
    BROWSER_DEFAULT_WEBGL 9244`;
  const TWO_CONSTANTS = `READ_BUFFER C02 UNPACK_ROW_LENGTH CF2 UNPACK_SKIP_ROWS CF3 UNPACK_SKIP_PIXELS CF4 PACK_ROW_LENGTH D02
    PACK_SKIP_ROWS D03 PACK_SKIP_PIXELS D04 COLOR 1800 DEPTH 1801 STENCIL 1802 RED 1903 RGB8 8051 RGBA8 8058 RGB10_A2 8059
    TEXTURE_BINDING_3D 806A UNPACK_SKIP_IMAGES 806D UNPACK_IMAGE_HEIGHT 806E TEXTURE_3D 806F TEXTURE_WRAP_R 8072
    MAX_3D_TEXTURE_SIZE 8073 UNSIGNED_INT_2_10_10_10_REV 8368 MAX_ELEMENTS_VERTICES 80E8 MAX_ELEMENTS_INDICES 80E9
    TEXTURE_MIN_LOD 813A TEXTURE_MAX_LOD 813B TEXTURE_BASE_LEVEL 813C TEXTURE_MAX_LEVEL 813D MIN 8007 MAX 8008
    DEPTH_COMPONENT24 81A6 MAX_TEXTURE_LOD_BIAS 84FD TEXTURE_COMPARE_MODE 884C TEXTURE_COMPARE_FUNC 884D CURRENT_QUERY 8865
    QUERY_RESULT 8866 QUERY_RESULT_AVAILABLE 8867 STREAM_READ 88E1 STREAM_COPY 88E2 STATIC_READ 88E5 STATIC_COPY 88E6
    DYNAMIC_READ 88E9 DYNAMIC_COPY 88EA MAX_DRAW_BUFFERS 8824 MAX_FRAGMENT_UNIFORM_COMPONENTS 8B49
    MAX_VERTEX_UNIFORM_COMPONENTS 8B4A SAMPLER_3D 8B5F SAMPLER_2D_SHADOW 8B62 FRAGMENT_SHADER_DERIVATIVE_HINT 8B8B
    PIXEL_PACK_BUFFER 88EB PIXEL_UNPACK_BUFFER 88EC PIXEL_PACK_BUFFER_BINDING 88ED PIXEL_UNPACK_BUFFER_BINDING 88EF
    FLOAT_MAT2x3 8B65 FLOAT_MAT2x4 8B66 FLOAT_MAT3x2 8B67 FLOAT_MAT3x4 8B68 FLOAT_MAT4x2 8B69 FLOAT_MAT4x3 8B6A SRGB 8C40
    SRGB8 8C41 SRGB8_ALPHA8 8C43 COMPARE_REF_TO_TEXTURE 884E RGBA32F 8814 RGB32F 8815 RGBA16F 881A RGB16F 881B
    VERTEX_ATTRIB_ARRAY_INTEGER 88FD MAX_ARRAY_TEXTURE_LAYERS 88FF MIN_PROGRAM_TEXEL_OFFSET 8904 MAX_PROGRAM_TEXEL_OFFSET 8905
    MAX_VARYING_COMPONENTS 8B4B TEXTURE_2D_ARRAY 8C1A TEXTURE_BINDING_2D_ARRAY 8C1D R11F_G11F_B10F 8C3A
    UNSIGNED_INT_10F_11F_11F_REV 8C3B RGB9_E5 8C3D UNSIGNED_INT_5_9_9_9_REV 8C3E TRANSFORM_FEEDBACK_BUFFER_MODE 8C7F
    MAX_TRANSFORM_FEEDBACK_SEPARATE_COMPONENTS 8C80 TRANSFORM_FEEDBACK_VARYINGS 8C83 TRANSFORM_FEEDBACK_BUFFER_START 8C84
    TRANSFORM_FEEDBACK_BUFFER_SIZE 8C85 TRANSFORM_FEEDBACK_PRIMITIVES_WRITTEN 8C88 RASTERIZER_DISCARD 8C89
    MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS 8C8A MAX_TRANSFORM_FEEDBACK_SEPARATE_ATTRIBS 8C8B INTERLEAVED_ATTRIBS 8C8C
    SEPARATE_ATTRIBS 8C8D TRANSFORM_FEEDBACK_BUFFER 8C8E TRANSFORM_FEEDBACK_BUFFER_BINDING 8C8F RGBA32UI 8D70 RGB32UI 8D71
    RGBA16UI 8D76 RGB16UI 8D77 RGBA8UI 8D7C RGB8UI 8D7D RGBA32I 8D82 RGB32I 8D83 RGBA16I 8D88 RGB16I 8D89 RGBA8I 8D8E
    RGB8I 8D8F RED_INTEGER 8D94 RGB_INTEGER 8D98 RGBA_INTEGER 8D99 SAMPLER_2D_ARRAY 8DC1 SAMPLER_2D_ARRAY_SHADOW 8DC4
    SAMPLER_CUBE_SHADOW 8DC5 UNSIGNED_INT_VEC2 8DC6 UNSIGNED_INT_VEC3 8DC7 UNSIGNED_INT_VEC4 8DC8 INT_SAMPLER_2D 8DCA
    INT_SAMPLER_3D 8DCB INT_SAMPLER_CUBE 8DCC INT_SAMPLER_2D_ARRAY 8DCF UNSIGNED_INT_SAMPLER_2D 8DD2
    UNSIGNED_INT_SAMPLER_3D 8DD3 UNSIGNED_INT_SAMPLER_CUBE 8DD4 UNSIGNED_INT_SAMPLER_2D_ARRAY 8DD7 DEPTH_COMPONENT32F 8CAC
    DEPTH32F_STENCIL8 8CAD FLOAT_32_UNSIGNED_INT_24_8_REV 8DAD FRAMEBUFFER_ATTACHMENT_COLOR_ENCODING 8210
    FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE 8211 FRAMEBUFFER_ATTACHMENT_RED_SIZE 8212 FRAMEBUFFER_ATTACHMENT_GREEN_SIZE 8213
    FRAMEBUFFER_ATTACHMENT_BLUE_SIZE 8214 FRAMEBUFFER_ATTACHMENT_ALPHA_SIZE 8215 FRAMEBUFFER_ATTACHMENT_DEPTH_SIZE 8216
    FRAMEBUFFER_ATTACHMENT_STENCIL_SIZE 8217 FRAMEBUFFER_DEFAULT 8218 UNSIGNED_INT_24_8 84FA DEPTH24_STENCIL8 88F0
    UNSIGNED_NORMALIZED 8C17 DRAW_FRAMEBUFFER_BINDING 8CA6 READ_FRAMEBUFFER 8CA8 DRAW_FRAMEBUFFER 8CA9
    READ_FRAMEBUFFER_BINDING 8CAA RENDERBUFFER_SAMPLES 8CAB FRAMEBUFFER_ATTACHMENT_TEXTURE_LAYER 8CD4 MAX_COLOR_ATTACHMENTS 8CDF
    FRAMEBUFFER_INCOMPLETE_MULTISAMPLE 8D56 MAX_SAMPLES 8D57 HALF_FLOAT 140B RG 8227 RG_INTEGER 8228 R8 8229 RG8 822B
    R16F 822D R32F 822E RG16F 822F RG32F 8230 R8I 8231 R8UI 8232 R16I 8233 R16UI 8234 R32I 8235 R32UI 8236 RG8I 8237
    RG8UI 8238 RG16I 8239 RG16UI 823A RG32I 823B RG32UI 823C VERTEX_ARRAY_BINDING 85B5 R8_SNORM 8F94 RG8_SNORM 8F95
    RGB8_SNORM 8F96 RGBA8_SNORM 8F97 SIGNED_NORMALIZED 8F9C COPY_READ_BUFFER 8F36 COPY_WRITE_BUFFER 8F37
    COPY_READ_BUFFER_BINDING 8F36 COPY_WRITE_BUFFER_BINDING 8F37 UNIFORM_BUFFER 8A11 UNIFORM_BUFFER_BINDING 8A28
    UNIFORM_BUFFER_START 8A29 UNIFORM_BUFFER_SIZE 8A2A MAX_VERTEX_UNIFORM_BLOCKS 8A2B MAX_FRAGMENT_UNIFORM_BLOCKS 8A2D
    MAX_COMBINED_UNIFORM_BLOCKS 8A2E MAX_UNIFORM_BUFFER_BINDINGS 8A2F MAX_UNIFORM_BLOCK_SIZE 8A30
    MAX_COMBINED_VERTEX_UNIFORM_COMPONENTS 8A31 MAX_COMBINED_FRAGMENT_UNIFORM_COMPONENTS 8A33
    UNIFORM_BUFFER_OFFSET_ALIGNMENT 8A34 ACTIVE_UNIFORM_BLOCKS 8A36 UNIFORM_TYPE 8A37 UNIFORM_SIZE 8A38
    UNIFORM_BLOCK_INDEX 8A3A UNIFORM_OFFSET 8A3B UNIFORM_ARRAY_STRIDE 8A3C UNIFORM_MATRIX_STRIDE 8A3D UNIFORM_IS_ROW_MAJOR 8A3E
    UNIFORM_BLOCK_BINDING 8A3F UNIFORM_BLOCK_DATA_SIZE 8A40 UNIFORM_BLOCK_ACTIVE_UNIFORMS 8A42
    UNIFORM_BLOCK_ACTIVE_UNIFORM_INDICES 8A43 UNIFORM_BLOCK_REFERENCED_BY_VERTEX_SHADER 8A44
    UNIFORM_BLOCK_REFERENCED_BY_FRAGMENT_SHADER 8A46 INVALID_INDEX FFFFFFFF MAX_VERTEX_OUTPUT_COMPONENTS 9122
    MAX_FRAGMENT_INPUT_COMPONENTS 9125 MAX_SERVER_WAIT_TIMEOUT 9111 OBJECT_TYPE 9112 SYNC_CONDITION 9113 SYNC_STATUS 9114
    SYNC_FLAGS 9115 SYNC_FENCE 9116 SYNC_GPU_COMMANDS_COMPLETE 9117 UNSIGNALED 9118 SIGNALED 9119 ALREADY_SIGNALED 911A
    TIMEOUT_EXPIRED 911B CONDITION_SATISFIED 911C WAIT_FAILED 911D SYNC_FLUSH_COMMANDS_BIT 1 VERTEX_ATTRIB_ARRAY_DIVISOR 88FE
    ANY_SAMPLES_PASSED 8C2F ANY_SAMPLES_PASSED_CONSERVATIVE 8D6A SAMPLER_BINDING 8919 RGB10_A2UI 906F
    INT_2_10_10_10_REV 8D9F TRANSFORM_FEEDBACK 8E22 TRANSFORM_FEEDBACK_PAUSED 8E23 TRANSFORM_FEEDBACK_ACTIVE 8E24
    TRANSFORM_FEEDBACK_BINDING 8E25 TEXTURE_IMMUTABLE_FORMAT 912F MAX_ELEMENT_INDEX 8D6B TEXTURE_IMMUTABLE_LEVELS 82DF
    MAX_CLIENT_WAIT_TIMEOUT_WEBGL 9247`;
  const parseConstants = (text) => {
    const t = text.trim().split(/\s+/);
    const out = [];
    for (let i = 0; i < t.length; i += 2) out.push([t[i], Number.parseInt(t[i + 1], 16)]);
    return out;
  };
  const oneConstants = parseConstants(ONE_CONSTANTS);
  for (let i = 0; i < 32; i++) oneConstants.push([`TEXTURE${i}`, 0x84C0 + i]);
  const twoConstants = oneConstants.concat(parseConstants(TWO_CONSTANTS), [['TIMEOUT_IGNORED', -1]]);
  for (let i = 0; i < 16; i++) twoConstants.push([`DRAW_BUFFER${i}`, 0x8825 + i]);
  for (let i = 1; i < 16; i++) twoConstants.push([`COLOR_ATTACHMENT${i}`, 0x8CE0 + i]);
  function putConstants(target, list) {
    for (const [name, value] of list) Object.defineProperty(target, name, { value, writable: false, enumerable: true, configurable: false });
  }

  // ---- A context's state here: its native id, its canvas, whether it is lost, its objects' wrappers by id. ----
  const byId = new Map(); // native id -> WeakRef of its state
  const S = (gl) => {
    const st = Slot.of(gl);
    if (st === undefined || st.version === undefined) throw new TypeError('Illegal invocation');
    return st;
  };
  const S2 = (gl) => {
    const st = S(gl);
    if (st.version !== 2) throw new TypeError('Illegal invocation');
    return st;
  };
  // Drawn into: its pixels taken at the end of this call (flush), its canvas's element told it changed.
  const drawn = new Set();
  function dirty(st) {
    if (st.marked) return;
    st.marked = true;
    drawn.add(st);
    const gl = st.ref.deref();
    if (gl) changed(gl);
  }
  // An error found here (a short array, a wrong overload): given by getError first, once a kind.
  function jsError(st, code) {
    if (!st.errors.includes(code)) st.errors.push(code);
  }
  const num = (r) => (Array.isArray(r) ? r[0] : r);
  // A method's name in its errors' messages, made once (no string a call).
  const names1 = new Map();
  const names2 = new Map();
  const one = (st, name) => {
    const m = st.version === 2 ? names2 : names1;
    let s = m.get(name);
    if (s === undefined) {
      s = `Failed to execute '${name}' on '${st.version === 2 ? 'WebGL2RenderingContext' : 'WebGLRenderingContext'}'`;
      m.set(name, s);
    }
    return s;
  };

  // getParameter's answers by name: objects, typed arrays, booleans.
  const P_OBJ = new Map([[0x8894, WebGLBuffer], [0x8895, WebGLBuffer], [0x8B8D, WebGLProgram], [0x8CA6, WebGLFramebuffer],
    [0x8CAA, WebGLFramebuffer], [0x8CA7, WebGLRenderbuffer], [0x8069, WebGLTexture], [0x8514, WebGLTexture], [0x806A, WebGLTexture],
    [0x8C1D, WebGLTexture], [0x85B5, WebGLVertexArrayObject], [0x8919, WebGLSampler], [0x8E25, WebGLTransformFeedback],
    [0x8C8F, WebGLBuffer], [0x8A28, WebGLBuffer], [0x8F36, WebGLBuffer], [0x8F37, WebGLBuffer], [0x88ED, WebGLBuffer], [0x88EF, WebGLBuffer]]);
  const P_I32 = new Set([0x0BA2, 0x0C10, 0x0D3A]);
  const P_F32 = new Set([0x846E, 0x846D, 0x0B70, 0x0C22, 0x8005]);
  const P_BOOL = new Set([0x0BE2, 0x0B44, 0x0B71, 0x0B72, 0x0BD0, 0x8037, 0x809E, 0x80A0, 0x80AB, 0x0C11, 0x0B90, 0x9240, 0x9241,
    0x8C89, 0x8E24, 0x8E23]);
  function parameter(st, pname, r) {
    if (r === null || r === undefined) return null;
    if (P_OBJ.has(pname)) return objectOf(st, num(r));
    if (P_I32.has(pname)) return new Int32Array(r);
    if (P_F32.has(pname)) return new Float32Array(r);
    if (pname === 0x0C23) return Array.from(r, Boolean);
    if (pname === 0x86A3) return new Uint32Array(r);
    if (P_BOOL.has(pname)) return !!num(r);
    return Array.isArray(r) ? (r.length ? r[0] : null) : r;
  }
  // getUniform's value by the uniform's type.
  const U_F = new Map([[0x1406, 1], [0x8B50, 2], [0x8B51, 3], [0x8B52, 4], [0x8B5A, 4], [0x8B5B, 9], [0x8B5C, 16], [0x8B65, 6],
    [0x8B66, 8], [0x8B67, 6], [0x8B68, 12], [0x8B69, 8], [0x8B6A, 12]]);
  const U_I = new Map([[0x1404, 1], [0x8B53, 2], [0x8B54, 3], [0x8B55, 4]]);
  const U_U = new Map([[0x1405, 1], [0x8DC6, 2], [0x8DC7, 3], [0x8DC8, 4]]);
  const U_B = new Map([[0x8B56, 1], [0x8B57, 2], [0x8B58, 3], [0x8B59, 4]]);
  function uniformValue(r) {
    if (!Array.isArray(r)) return null;
    const [type, v] = r;
    if (U_F.has(type)) return U_F.get(type) === 1 ? v[0] : new Float32Array(v);
    if (U_I.has(type)) return U_I.get(type) === 1 ? v[0] : new Int32Array(v);
    if (U_U.has(type)) return U_U.get(type) === 1 ? v[0] : new Uint32Array(v);
    if (U_B.has(type)) return U_B.get(type) === 1 ? !!v[0] : Array.from(v, Boolean);
    return v[0]; // a sampler: its unit
  }

  // A uniform location's slots (its program, index and the program's link it is of).
  function locationOf(st, loc, what) {
    const v = Slot.of(loc);
    if (!v || v.loc === undefined) throw new TypeError(`${what}: parameter 1 is not of type 'WebGLUniformLocation'.`);
    return v;
  }
  // uniform[1234][fiu](location, x, y, z, w).
  function uniformScalars(gl, name, loc, type, base, n, x, y, z, w) {
    const st = S(gl);
    if (loc === null || loc === undefined) return;
    const u = locationOf(st, loc, one(st, name));
    if (st.lost) return;
    const a = base === 0 ? st.fs : base === 1 ? st.is : st.us;
    a[0] = x; a[1] = y; a[2] = z; a[3] = w;
    native(st.id, OP.uniform, u.st === st ? u.program : FOREIGN, u.loc, u.gen, type, 0, a, 0, n);
  }
  // uniform*v and uniformMatrix*fv: (location, [transpose,] data, srcOffset, srcLength).
  function uniformArray(gl, name, loc, type, base, transpose, data, srcOffset, srcLength) {
    const st = S(gl);
    const what = one(st, name);
    const values = base === 0 ? f32(data, what, 2) : base === 1 ? i32(data, what, 2) : u32(data, what, 2);
    if (loc === null || loc === undefined) return;
    const u = locationOf(st, loc, what);
    if (st.lost) return;
    native(st.id, OP.uniform, u.st === st ? u.program : FOREIGN, u.loc, u.gen, type, transpose ? 1 : 0, values, ull(srcOffset), srcLength >>> 0);
  }

  // A TexImageSource's pixels: { px (straight RGBA rows), w, h, kind (3, or 4 for an ImageBitmap: unpack flags left
  // alone) }; a SecurityError for another origin's; nothing drawn yet: 0 x 0.
  function domPixels(st, source, what) {
    const data = imageDataOf(source);
    if (data) return { __proto__: null, px: data.px || new Uint8Array(0), w: data.px ? data.w : 0, h: data.px ? data.h : 0, kind: 3 };
    let r;
    try {
      r = imageSource(source, what);
    } catch (e) {
      if (e instanceof TypeError) throw e;
      // A broken image, a canvas of no pixels: nothing uploaded (a browser's INVALID_VALUE).
      jsError(st, 0x501);
      return null;
    }
    if (r === null) return { __proto__: null, px: new Uint8Array(0), w: 0, h: 0, kind: 3 };
    if (r.svg) {
      // An SVG image at its own size, whole pixels; one that does not say it is no texture (a browser's INVALID_VALUE).
      r = r.svg.width >= 0 && r.svg.height >= 0 ? svgAtItsSize(r, 0, 0) : null;
      if (r === null) {
        jsError(st, 0x501);
        return null;
      }
    }
    if (!r.clean) throw fail('SecurityError', `${what}: The image element contains cross-origin data, and may not be loaded.`);
    if (!r.w || !r.h) return { __proto__: null, px: new Uint8Array(0), w: 0, h: 0, kind: 3 };
    let px = r.px;
    if (!px) {
      try { px = new Uint8Array(r.w * r.h * 4); } catch { jsError(st, 0x505); return null; }
    }
    return { __proto__: null, px, w: r.w, h: r.h, kind: deps.isBitmap(source) ? 4 : 3 };
  }
  // texImage/texSubImage, 2D and 3D: `op` 0 image, 1 sub; the call's own arguments after its fixed ones in `rest`.
  function texCall(st, name, op, dims, target, level, internal, x, y, z, w, h, d, border, format, type, src, srcOffset, viaSource) {
    if (st.lost) return;
    const what = one(st, name);
    if (viaSource) {
      const p = domPixels(st, src, what);
      if (!p) return;
      const sw = dims === 3 ? w : p.w;
      const sh = dims === 3 ? h : p.h;
      native(st.id, OP.texImage, op, target, level, internal, x, y, z, sw, sh, dims === 3 ? d : 1, border, format, type, p.kind, p.px, 0, dims);
      return;
    }
    if (src === null || src === undefined) {
      native(st.id, OP.texImage, op, target, level, internal, x, y, z, w, h, d, border, format, type, 0, null, 0, dims);
    } else if (typeof src === 'object' && isView(src)) {
      native(st.id, OP.texImage, op, target, level, internal, x, y, z, w, h, d, border, format, type, 1, src, ull(srcOffset), dims);
    } else {
      native(st.id, OP.texImage, op, target, level, internal, x, y, z, w, h, d, border, format, type, 2, null, ll(src), dims);
    }
  }
  // Whether a value is a TexImageSource rather than a view or a PBO offset.
  const isSourceArg = (v) => v !== null && typeof v === 'object' && !isView(v);

  function deleteCall(gl, v, cls, name) {
    const st = S(gl);
    if (v === null || v === undefined) return;
    const id = idOf(st, v, cls, one(st, name), 1);
    if (st.lost) return;
    const o = Slot.of(v);
    native(st.id, OP.deleteObject, o.kind, id);
    if (id !== FOREIGN) o.deleted = true;
  }
  function isCall(gl, v, cls, name) {
    const st = S(gl);
    if (v === null || v === undefined) return false;
    const id = idOf(st, v, cls, one(st, name), 1);
    if (st.lost || id === FOREIGN) return false;
    return native(st.id, OP.isObject, Slot.of(v).kind, id) === true;
  }
  const createCall = (gl, cls, kind) => {
    const st = S(gl);
    if (st.lost) return null;
    return created(st, cls, kind, native(st.id, OP.createObject, kind));
  };
  function activeInfo(r) {
    if (!Array.isArray(r)) return null;
    return make(WebGLActiveInfo, { info: true, size: r[0], type: r[1], name: r[2] });
  }

  // A view whose bytes WebGL takes whatever its type (bufferData, bufferSubData, getBufferSubData): a DataView as a
  // Uint8Array of the same bytes (QuickJS's natives read no DataView).
  const dvGetter = (name) => Object.getOwnPropertyDescriptor(DataView.prototype, name).get;
  const dvBuffer = dvGetter('buffer');
  const dvOffset = dvGetter('byteOffset');
  const dvLength = dvGetter('byteLength');
  const apply = Reflect.apply;
  const bytesOf = (v) => (v instanceof DataView ? new Uint8Array(apply(dvBuffer, v, []), apply(dvOffset, v, []), apply(dvLength, v, [])) : v);

  // ---- WebGLRenderingContextBase (and its overloads, WebGL 2's included where they differ by their arguments). ----
  const base = {
    get canvas() { return S(this).canvas; },
    get drawingBufferWidth() { const st = S(this); return st.lost ? 0 : st.w; },
    get drawingBufferHeight() { const st = S(this); return st.lost ? 0 : st.h; },
    get drawingBufferColorSpace() { return S(this).colorSpace; },
    set drawingBufferColorSpace(v) { const st = S(this); v = String(v); if (v === 'srgb' || v === 'display-p3') st.colorSpace = v; },
    get unpackColorSpace() { return S(this).unpackColorSpace; },
    set unpackColorSpace(v) { const st = S(this); v = String(v); if (v === 'srgb' || v === 'display-p3') st.unpackColorSpace = v; },
    getContextAttributes() {
      const st = S(this);
      if (st.lost) return null;
      const a = st.attrs;
      return { alpha: a.alpha, antialias: a.antialias, depth: a.depth, desynchronized: false, failIfMajorPerformanceCaveat: a.failIfMajorPerformanceCaveat,
        powerPreference: a.powerPreference, premultipliedAlpha: a.premultipliedAlpha, preserveDrawingBuffer: a.preserveDrawingBuffer,
        stencil: a.stencil, xrCompatible: false };
    },
    isContextLost() { return S(this).lost; },
    makeXRCompatible() { S(this); return Promise.reject(fail('InvalidStateError', 'WebXR is not supported.')); },
    getSupportedExtensions() {
      const st = S(this);
      if (st.lost) return null;
      return native(st.id, OP.extensions).slice();
    },
    getExtension(name) {
      const st = S(this);
      need(arguments.length, 1, one(st, 'getExtension'));
      if (st.lost) return null;
      const r = native(st.id, OP.enableExtension, String(name));
      if (typeof r !== 'string') return null;
      let ext = st.exts.get(r);
      if (!ext) st.exts.set(r, (ext = makeExtension(st, r)));
      return ext;
    },

    activeTexture(texture) { const st = S(this); need(arguments.length, 1, one(st, 'activeTexture')); if (!st.lost) native(st.id, OP.activeTexture, texture >>> 0); },
    attachShader(program, shader) {
      const st = S(this); const what = one(st, 'attachShader'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1); const s = shaderId(st, shader, what, 2);
      if (shader === null || shader === undefined) throw new TypeError(`${what}: parameter 2 is not of type 'WebGLShader'.`);
      if (!st.lost) native(st.id, OP.attachShader, p, s);
    },
    detachShader(program, shader) {
      const st = S(this); const what = one(st, 'detachShader'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1); const s = shaderId(st, shader, what, 2);
      if (shader === null || shader === undefined) throw new TypeError(`${what}: parameter 2 is not of type 'WebGLShader'.`);
      if (!st.lost) native(st.id, OP.detachShader, p, s);
    },
    bindAttribLocation(program, index, name) {
      const st = S(this); const what = one(st, 'bindAttribLocation'); need(arguments.length, 3, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (!st.lost) native(st.id, OP.bindAttribLocation, p, index >>> 0, String(name));
    },
    bindBuffer(target, buffer) {
      const st = S(this); const what = one(st, 'bindBuffer'); need(arguments.length, 2, what);
      const id = idOf(st, buffer, WebGLBuffer, what, 2);
      if (!st.lost) native(st.id, OP.bindBuffer, target >>> 0, id);
    },
    bindFramebuffer(target, framebuffer) {
      const st = S(this); const what = one(st, 'bindFramebuffer'); need(arguments.length, 2, what);
      const id = idOf(st, framebuffer, WebGLFramebuffer, what, 2);
      if (!st.lost) native(st.id, OP.bindFramebuffer, target >>> 0, id);
    },
    bindRenderbuffer(target, renderbuffer) {
      const st = S(this); const what = one(st, 'bindRenderbuffer'); need(arguments.length, 2, what);
      const id = idOf(st, renderbuffer, WebGLRenderbuffer, what, 2);
      if (!st.lost) native(st.id, OP.bindRenderbuffer, target >>> 0, id);
    },
    bindTexture(target, texture) {
      const st = S(this); const what = one(st, 'bindTexture'); need(arguments.length, 2, what);
      const id = idOf(st, texture, WebGLTexture, what, 2);
      if (!st.lost) native(st.id, OP.bindTexture, target >>> 0, id);
    },
    blendColor(r, g, b, a) { const st = S(this); need(arguments.length, 4, one(st, 'blendColor')); if (!st.lost) native(st.id, OP.blendColor, +r, +g, +b, +a); },
    blendEquation(mode) { const st = S(this); need(arguments.length, 1, one(st, 'blendEquation')); mode >>>= 0; if (!st.lost) native(st.id, OP.blendEquationSeparate, mode, mode); },
    blendEquationSeparate(rgb, alpha) { const st = S(this); need(arguments.length, 2, one(st, 'blendEquationSeparate')); if (!st.lost) native(st.id, OP.blendEquationSeparate, rgb >>> 0, alpha >>> 0); },
    blendFunc(s, d) { const st = S(this); need(arguments.length, 2, one(st, 'blendFunc')); s >>>= 0; d >>>= 0; if (!st.lost) native(st.id, OP.blendFuncSeparate, s, d, s, d); },
    blendFuncSeparate(sr, dr, sa, da) { const st = S(this); need(arguments.length, 4, one(st, 'blendFuncSeparate')); if (!st.lost) native(st.id, OP.blendFuncSeparate, sr >>> 0, dr >>> 0, sa >>> 0, da >>> 0); },
    checkFramebufferStatus(target) {
      const st = S(this); need(arguments.length, 1, one(st, 'checkFramebufferStatus'));
      if (st.lost) return 0x8CDD;
      return num(native(st.id, OP.checkFramebufferStatus, target >>> 0)) ?? 0;
    },
    clear(mask) { const st = S(this); need(arguments.length, 1, one(st, 'clear')); if (st.lost) return; native(st.id, OP.clear, mask >>> 0); dirty(st); },
    clearColor(r, g, b, a) { const st = S(this); need(arguments.length, 4, one(st, 'clearColor')); if (!st.lost) native(st.id, OP.clearColor, +r, +g, +b, +a); },
    clearDepth(depth) { const st = S(this); need(arguments.length, 1, one(st, 'clearDepth')); if (!st.lost) native(st.id, OP.clearDepth, +depth); },
    clearStencil(s) { const st = S(this); need(arguments.length, 1, one(st, 'clearStencil')); if (!st.lost) native(st.id, OP.clearStencil, s | 0); },
    colorMask(r, g, b, a) { const st = S(this); need(arguments.length, 4, one(st, 'colorMask')); if (!st.lost) native(st.id, OP.colorMask, r ? 1 : 0, g ? 1 : 0, b ? 1 : 0, a ? 1 : 0); },
    compileShader(shader) {
      const st = S(this); const what = one(st, 'compileShader'); need(arguments.length, 1, what);
      if (shader === null || shader === undefined) throw new TypeError(`${what}: parameter 1 is not of type 'WebGLShader'.`);
      const id = shaderId(st, shader, what, 1);
      if (!st.lost) native(st.id, OP.compileShader, id);
    },
    copyTexImage2D(target, level, internalformat, x, y, width, height, border) {
      const st = S(this); need(arguments.length, 8, one(st, 'copyTexImage2D'));
      if (!st.lost) native(st.id, OP.copyTexImage2D, target >>> 0, level | 0, internalformat >>> 0, x | 0, y | 0, width | 0, height | 0, border | 0);
    },
    copyTexSubImage2D(target, level, xoffset, yoffset, x, y, width, height) {
      const st = S(this); need(arguments.length, 8, one(st, 'copyTexSubImage2D'));
      if (!st.lost) native(st.id, OP.copyTexSubImage, target >>> 0, level | 0, xoffset | 0, yoffset | 0, 0, x | 0, y | 0, width | 0, height | 0, 2);
    },
    createBuffer() { return createCall(this, WebGLBuffer, K.buffer); },
    createFramebuffer() { return createCall(this, WebGLFramebuffer, K.framebuffer); },
    createProgram() { return createCall(this, WebGLProgram, K.program); },
    createRenderbuffer() { return createCall(this, WebGLRenderbuffer, K.renderbuffer); },
    createTexture() { return createCall(this, WebGLTexture, K.texture); },
    createShader(type) {
      const st = S(this); need(arguments.length, 1, one(st, 'createShader'));
      if (st.lost) return null;
      type >>>= 0;
      const kind = type === 0x8B31 ? K.vertexShader : type === 0x8B30 ? K.fragmentShader : 0;
      return created(st, WebGLShader, kind, native(st.id, OP.createObject, kind));
    },
    cullFace(mode) { const st = S(this); need(arguments.length, 1, one(st, 'cullFace')); if (!st.lost) native(st.id, OP.cullFace, mode >>> 0); },
    deleteBuffer(v) { deleteCall(this, v, WebGLBuffer, 'deleteBuffer'); },
    deleteFramebuffer(v) { deleteCall(this, v, WebGLFramebuffer, 'deleteFramebuffer'); },
    deleteProgram(v) { deleteCall(this, v, WebGLProgram, 'deleteProgram'); },
    deleteRenderbuffer(v) { deleteCall(this, v, WebGLRenderbuffer, 'deleteRenderbuffer'); },
    deleteShader(v) { deleteCall(this, v, WebGLShader, 'deleteShader'); },
    deleteTexture(v) { deleteCall(this, v, WebGLTexture, 'deleteTexture'); },
    depthFunc(func) { const st = S(this); need(arguments.length, 1, one(st, 'depthFunc')); if (!st.lost) native(st.id, OP.depthFunc, func >>> 0); },
    depthMask(flag) { const st = S(this); need(arguments.length, 1, one(st, 'depthMask')); if (!st.lost) native(st.id, OP.depthMask, flag ? 1 : 0); },
    depthRange(near, far) { const st = S(this); need(arguments.length, 2, one(st, 'depthRange')); if (!st.lost) native(st.id, OP.depthRange, +near, +far); },
    disable(cap) { const st = S(this); need(arguments.length, 1, one(st, 'disable')); if (!st.lost) native(st.id, OP.disable, cap >>> 0); },
    disableVertexAttribArray(index) { const st = S(this); need(arguments.length, 1, one(st, 'disableVertexAttribArray')); if (!st.lost) native(st.id, OP.attribArray, index >>> 0, 0); },
    drawArrays(mode, first, count) {
      const st = S(this); need(arguments.length, 3, one(st, 'drawArrays'));
      if (st.lost) return;
      native(st.id, OP.drawArrays, mode >>> 0, first | 0, count | 0, -1);
      dirty(st);
    },
    drawElements(mode, count, type, offset) {
      const st = S(this); need(arguments.length, 4, one(st, 'drawElements'));
      if (st.lost) return;
      native(st.id, OP.drawElements, mode >>> 0, count | 0, type >>> 0, ll(offset), -1);
      dirty(st);
    },
    enable(cap) { const st = S(this); need(arguments.length, 1, one(st, 'enable')); if (!st.lost) native(st.id, OP.enable, cap >>> 0); },
    enableVertexAttribArray(index) { const st = S(this); need(arguments.length, 1, one(st, 'enableVertexAttribArray')); if (!st.lost) native(st.id, OP.attribArray, index >>> 0, 1); },
    finish() { const st = S(this); if (!st.lost) native(st.id, OP.finish); },
    flush() { const st = S(this); if (!st.lost) native(st.id, OP.flush); },
    framebufferRenderbuffer(target, attachment, rbtarget, renderbuffer) {
      const st = S(this); const what = one(st, 'framebufferRenderbuffer'); need(arguments.length, 4, what);
      const id = idOf(st, renderbuffer, WebGLRenderbuffer, what, 4);
      if (!st.lost) native(st.id, OP.framebufferRenderbuffer, target >>> 0, attachment >>> 0, rbtarget >>> 0, id);
    },
    framebufferTexture2D(target, attachment, textarget, texture, level) {
      const st = S(this); const what = one(st, 'framebufferTexture2D'); need(arguments.length, 5, what);
      const id = idOf(st, texture, WebGLTexture, what, 4);
      if (!st.lost) native(st.id, OP.framebufferTexture2D, target >>> 0, attachment >>> 0, textarget >>> 0, id, level | 0);
    },
    frontFace(mode) { const st = S(this); need(arguments.length, 1, one(st, 'frontFace')); if (!st.lost) native(st.id, OP.frontFace, mode >>> 0); },
    generateMipmap(target) { const st = S(this); need(arguments.length, 1, one(st, 'generateMipmap')); if (!st.lost) native(st.id, OP.generateMipmap, target >>> 0); },
    getActiveAttrib(program, index) {
      const st = S(this); const what = one(st, 'getActiveAttrib'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      return st.lost ? null : activeInfo(native(st.id, OP.getActiveAttrib, p, index >>> 0));
    },
    getActiveUniform(program, index) {
      const st = S(this); const what = one(st, 'getActiveUniform'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      return st.lost ? null : activeInfo(native(st.id, OP.getActiveUniform, p, index >>> 0));
    },
    getAttachedShaders(program) {
      const st = S(this); const what = one(st, 'getAttachedShaders'); need(arguments.length, 1, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (st.lost) return null;
      const r = native(st.id, OP.getAttachedShaders, p);
      return Array.isArray(r) ? r.map((id) => objectOf(st, id)).filter((o) => o !== null) : null;
    },
    getAttribLocation(program, name) {
      const st = S(this); const what = one(st, 'getAttribLocation'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (st.lost) return -1;
      return num(native(st.id, OP.getAttribLocation, p, String(name))) ?? -1;
    },
    getBufferParameter(target, pname) {
      const st = S(this); need(arguments.length, 2, one(st, 'getBufferParameter'));
      return st.lost ? null : num(native(st.id, OP.getBufferParameter, target >>> 0, pname >>> 0)) ?? null;
    },
    getParameter(pname) {
      const st = S(this); need(arguments.length, 1, one(st, 'getParameter'));
      if (st.lost) return null;
      pname >>>= 0;
      return parameter(st, pname, native(st.id, OP.getParameter, pname));
    },
    getError() {
      const st = S(this);
      if (st.lost) {
        if (st.lostTold) return 0;
        st.lostTold = true;
        return 0x9242;
      }
      if (st.errors.length) return st.errors.shift();
      return num(native(st.id, OP.getError)) ?? 0;
    },
    getFramebufferAttachmentParameter(target, attachment, pname) {
      const st = S(this); need(arguments.length, 3, one(st, 'getFramebufferAttachmentParameter'));
      if (st.lost) return null;
      const r = native(st.id, OP.getFramebufferAttachmentParameter, target >>> 0, attachment >>> 0, pname >>> 0);
      if (Array.isArray(r) && r.length === 2 && (pname >>> 0) === 0x8CD1) return objectOf(st, r[1]);
      return r === null ? null : num(r);
    },
    getProgramParameter(program, pname) {
      const st = S(this); const what = one(st, 'getProgramParameter'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      // (KHR_parallel_shader_compile: a lost context's programs are complete)
      if (st.lost) return (pname >>> 0) === 0x91B1 && st.exts.has('KHR_parallel_shader_compile') ? true : null;
      return num(native(st.id, OP.getProgramParameter, p, pname >>> 0)) ?? null;
    },
    getProgramInfoLog(program) {
      const st = S(this); const what = one(st, 'getProgramInfoLog'); need(arguments.length, 1, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (st.lost) return null;
      const r = native(st.id, OP.getProgramInfoLog, p);
      return typeof r === 'string' ? r : null;
    },
    getRenderbufferParameter(target, pname) {
      const st = S(this); need(arguments.length, 2, one(st, 'getRenderbufferParameter'));
      return st.lost ? null : num(native(st.id, OP.getRenderbufferParameter, target >>> 0, pname >>> 0)) ?? null;
    },
    getShaderParameter(shader, pname) {
      const st = S(this); const what = one(st, 'getShaderParameter'); need(arguments.length, 2, what);
      if (shader === null || shader === undefined) throw new TypeError(`${what}: parameter 1 is not of type 'WebGLShader'.`);
      const s = shaderId(st, shader, what, 1);
      if (st.lost) return (pname >>> 0) === 0x91B1 && st.exts.has('KHR_parallel_shader_compile') ? true : null;
      return num(native(st.id, OP.getShaderParameter, s, pname >>> 0)) ?? null;
    },
    getShaderPrecisionFormat(shadertype, precisiontype) {
      const st = S(this); need(arguments.length, 2, one(st, 'getShaderPrecisionFormat'));
      if (st.lost) return null;
      const r = native(st.id, OP.getShaderPrecisionFormat, shadertype >>> 0, precisiontype >>> 0);
      if (!Array.isArray(r)) return null;
      return make(WebGLShaderPrecisionFormat, { info: true, rangeMin: r[0], rangeMax: r[1], precision: r[2] });
    },
    getShaderInfoLog(shader) {
      const st = S(this); const what = one(st, 'getShaderInfoLog'); need(arguments.length, 1, what);
      if (shader === null || shader === undefined) throw new TypeError(`${what}: parameter 1 is not of type 'WebGLShader'.`);
      const s = shaderId(st, shader, what, 1);
      if (st.lost) return null;
      const r = native(st.id, OP.getShaderInfoLog, s);
      return typeof r === 'string' ? r : null;
    },
    getShaderSource(shader) {
      const st = S(this); const what = one(st, 'getShaderSource'); need(arguments.length, 1, what);
      if (shader === null || shader === undefined) throw new TypeError(`${what}: parameter 1 is not of type 'WebGLShader'.`);
      const s = shaderId(st, shader, what, 1);
      if (st.lost) return null;
      const r = native(st.id, OP.getShaderSource, s);
      return typeof r === 'string' ? r : null;
    },
    getTexParameter(target, pname) {
      const st = S(this); need(arguments.length, 2, one(st, 'getTexParameter'));
      return st.lost ? null : num(native(st.id, OP.getTexParameter, target >>> 0, pname >>> 0)) ?? null;
    },
    getUniform(program, location) {
      const st = S(this); const what = one(st, 'getUniform'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (location === null || location === undefined) throw new TypeError(`${what}: parameter 2 is not of type 'WebGLUniformLocation'.`);
      const u = locationOf(st, location, what);
      if (st.lost) return null;
      return uniformValue(native(st.id, OP.getUniform, u.st === st && u.program === p ? p : FOREIGN, u.loc, u.gen));
    },
    getUniformLocation(program, name) {
      const st = S(this); const what = one(st, 'getUniformLocation'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (st.lost) return null;
      const r = native(st.id, OP.getUniformLocation, p, String(name));
      if (!Array.isArray(r)) return null;
      return make(WebGLUniformLocation, { st, program: p, loc: r[0], gen: r[1] });
    },
    getVertexAttrib(index, pname) {
      const st = S(this); need(arguments.length, 2, one(st, 'getVertexAttrib'));
      if (st.lost) return null;
      pname >>>= 0;
      const r = native(st.id, OP.getVertexAttrib, index >>> 0, pname);
      if (r === null || r === undefined) return null;
      if (pname === 0x889F) return objectOf(st, num(r));
      if (pname === 0x8626) return r[0] === 1 ? new Int32Array(r[1]) : r[0] === 2 ? new Uint32Array(r[1]) : new Float32Array(r[1]);
      return num(r);
    },
    getVertexAttribOffset(index, pname) {
      const st = S(this); need(arguments.length, 2, one(st, 'getVertexAttribOffset'));
      return st.lost ? 0 : num(native(st.id, OP.getVertexAttribOffset, index >>> 0, pname >>> 0)) ?? 0;
    },
    hint(target, mode) { const st = S(this); need(arguments.length, 2, one(st, 'hint')); if (!st.lost) native(st.id, OP.hint, target >>> 0, mode >>> 0); },
    isBuffer(v) { return isCall(this, v, WebGLBuffer, 'isBuffer'); },
    isEnabled(cap) {
      const st = S(this); need(arguments.length, 1, one(st, 'isEnabled'));
      return st.lost ? false : !!num(native(st.id, OP.isEnabled, cap >>> 0));
    },
    isFramebuffer(v) { return isCall(this, v, WebGLFramebuffer, 'isFramebuffer'); },
    isProgram(v) { return isCall(this, v, WebGLProgram, 'isProgram'); },
    isRenderbuffer(v) { return isCall(this, v, WebGLRenderbuffer, 'isRenderbuffer'); },
    isShader(v) { return isCall(this, v, WebGLShader, 'isShader'); },
    isTexture(v) { return isCall(this, v, WebGLTexture, 'isTexture'); },
    lineWidth(width) { const st = S(this); need(arguments.length, 1, one(st, 'lineWidth')); if (!st.lost) native(st.id, OP.lineWidth, +width); },
    linkProgram(program) {
      const st = S(this); const what = one(st, 'linkProgram'); need(arguments.length, 1, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (!st.lost) native(st.id, OP.linkProgram, p);
    },
    pixelStorei(pname, param) { const st = S(this); need(arguments.length, 2, one(st, 'pixelStorei')); if (!st.lost) native(st.id, OP.pixelStorei, pname >>> 0, param | 0); },
    polygonOffset(factor, units) { const st = S(this); need(arguments.length, 2, one(st, 'polygonOffset')); if (!st.lost) native(st.id, OP.polygonOffset, +factor, +units); },
    renderbufferStorage(target, internalformat, width, height) {
      const st = S(this); need(arguments.length, 4, one(st, 'renderbufferStorage'));
      if (!st.lost) native(st.id, OP.renderbufferStorage, target >>> 0, -1, internalformat >>> 0, width | 0, height | 0);
    },
    sampleCoverage(value, invert) { const st = S(this); need(arguments.length, 2, one(st, 'sampleCoverage')); if (!st.lost) native(st.id, OP.sampleCoverage, +value, invert ? 1 : 0); },
    scissor(x, y, width, height) { const st = S(this); need(arguments.length, 4, one(st, 'scissor')); if (!st.lost) native(st.id, OP.scissor, x | 0, y | 0, width | 0, height | 0); },
    shaderSource(shader, source) {
      const st = S(this); const what = one(st, 'shaderSource'); need(arguments.length, 2, what);
      if (shader === null || shader === undefined) throw new TypeError(`${what}: parameter 1 is not of type 'WebGLShader'.`);
      const s = shaderId(st, shader, what, 1);
      source = String(source);
      if (!st.lost) native(st.id, OP.shaderSource, s, source);
    },
    stencilFunc(func, ref, mask) { const st = S(this); need(arguments.length, 3, one(st, 'stencilFunc')); if (!st.lost) native(st.id, OP.stencilFuncSeparate, 0x408, func >>> 0, ref | 0, mask >>> 0); },
    stencilFuncSeparate(face, func, ref, mask) { const st = S(this); need(arguments.length, 4, one(st, 'stencilFuncSeparate')); if (!st.lost) native(st.id, OP.stencilFuncSeparate, face >>> 0, func >>> 0, ref | 0, mask >>> 0); },
    stencilMask(mask) { const st = S(this); need(arguments.length, 1, one(st, 'stencilMask')); if (!st.lost) native(st.id, OP.stencilMaskSeparate, 0x408, mask >>> 0); },
    stencilMaskSeparate(face, mask) { const st = S(this); need(arguments.length, 2, one(st, 'stencilMaskSeparate')); if (!st.lost) native(st.id, OP.stencilMaskSeparate, face >>> 0, mask >>> 0); },
    stencilOp(fail_, zfail, zpass) { const st = S(this); need(arguments.length, 3, one(st, 'stencilOp')); if (!st.lost) native(st.id, OP.stencilOpSeparate, 0x408, fail_ >>> 0, zfail >>> 0, zpass >>> 0); },
    stencilOpSeparate(face, fail_, zfail, zpass) { const st = S(this); need(arguments.length, 4, one(st, 'stencilOpSeparate')); if (!st.lost) native(st.id, OP.stencilOpSeparate, face >>> 0, fail_ >>> 0, zfail >>> 0, zpass >>> 0); },
    texParameterf(target, pname, param) { const st = S(this); need(arguments.length, 3, one(st, 'texParameterf')); if (!st.lost) native(st.id, OP.texParameter, target >>> 0, pname >>> 0, +param); },
    texParameteri(target, pname, param) { const st = S(this); need(arguments.length, 3, one(st, 'texParameteri')); if (!st.lost) native(st.id, OP.texParameter, target >>> 0, pname >>> 0, param | 0); },
    useProgram(program) {
      const st = S(this); const what = one(st, 'useProgram'); need(arguments.length, 1, what);
      const p = idOf(st, program, WebGLProgram, what, 1);
      if (!st.lost) native(st.id, OP.useProgram, p);
    },
    validateProgram(program) {
      const st = S(this); const what = one(st, 'validateProgram'); need(arguments.length, 1, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (!st.lost) native(st.id, OP.validateProgram, p);
    },
    vertexAttribPointer(index, size, type, normalized, stride, offset) {
      const st = S(this); need(arguments.length, 6, one(st, 'vertexAttribPointer'));
      if (!st.lost) native(st.id, OP.vertexAttribPointer, index >>> 0, size | 0, type >>> 0, normalized ? 1 : 0, stride | 0, ll(offset), 0);
    },
    viewport(x, y, width, height) { const st = S(this); need(arguments.length, 4, one(st, 'viewport')); if (!st.lost) native(st.id, OP.viewport, x | 0, y | 0, width | 0, height | 0); },

    // uniform*: scalars, arrays, matrices.
    uniform1f(l, x) { need(arguments.length, 2, 'uniform1f'); uniformScalars(this, 'uniform1f', l, 0x1406, 0, 1, +x, 0, 0, 0); },
    uniform2f(l, x, y) { need(arguments.length, 3, 'uniform2f'); uniformScalars(this, 'uniform2f', l, 0x8B50, 0, 2, +x, +y, 0, 0); },
    uniform3f(l, x, y, z) { need(arguments.length, 4, 'uniform3f'); uniformScalars(this, 'uniform3f', l, 0x8B51, 0, 3, +x, +y, +z, 0); },
    uniform4f(l, x, y, z, w) { need(arguments.length, 5, 'uniform4f'); uniformScalars(this, 'uniform4f', l, 0x8B52, 0, 4, +x, +y, +z, +w); },
    uniform1i(l, x) { need(arguments.length, 2, 'uniform1i'); uniformScalars(this, 'uniform1i', l, 0x1404, 1, 1, x | 0, 0, 0, 0); },
    uniform2i(l, x, y) { need(arguments.length, 3, 'uniform2i'); uniformScalars(this, 'uniform2i', l, 0x8B53, 1, 2, x | 0, y | 0, 0, 0); },
    uniform3i(l, x, y, z) { need(arguments.length, 4, 'uniform3i'); uniformScalars(this, 'uniform3i', l, 0x8B54, 1, 3, x | 0, y | 0, z | 0, 0); },
    uniform4i(l, x, y, z, w) { need(arguments.length, 5, 'uniform4i'); uniformScalars(this, 'uniform4i', l, 0x8B55, 1, 4, x | 0, y | 0, z | 0, w | 0); },
    uniform1fv(l, v, o, n) { need(arguments.length, 2, 'uniform1fv'); uniformArray(this, 'uniform1fv', l, 0x1406, 0, false, v, o, n); },
    uniform2fv(l, v, o, n) { need(arguments.length, 2, 'uniform2fv'); uniformArray(this, 'uniform2fv', l, 0x8B50, 0, false, v, o, n); },
    uniform3fv(l, v, o, n) { need(arguments.length, 2, 'uniform3fv'); uniformArray(this, 'uniform3fv', l, 0x8B51, 0, false, v, o, n); },
    uniform4fv(l, v, o, n) { need(arguments.length, 2, 'uniform4fv'); uniformArray(this, 'uniform4fv', l, 0x8B52, 0, false, v, o, n); },
    uniform1iv(l, v, o, n) { need(arguments.length, 2, 'uniform1iv'); uniformArray(this, 'uniform1iv', l, 0x1404, 1, false, v, o, n); },
    uniform2iv(l, v, o, n) { need(arguments.length, 2, 'uniform2iv'); uniformArray(this, 'uniform2iv', l, 0x8B53, 1, false, v, o, n); },
    uniform3iv(l, v, o, n) { need(arguments.length, 2, 'uniform3iv'); uniformArray(this, 'uniform3iv', l, 0x8B54, 1, false, v, o, n); },
    uniform4iv(l, v, o, n) { need(arguments.length, 2, 'uniform4iv'); uniformArray(this, 'uniform4iv', l, 0x8B55, 1, false, v, o, n); },
    uniformMatrix2fv(l, t, v, o, n) { need(arguments.length, 3, 'uniformMatrix2fv'); uniformArray(this, 'uniformMatrix2fv', l, 0x8B5A, 0, t, v, o, n); },
    uniformMatrix3fv(l, t, v, o, n) { need(arguments.length, 3, 'uniformMatrix3fv'); uniformArray(this, 'uniformMatrix3fv', l, 0x8B5B, 0, t, v, o, n); },
    uniformMatrix4fv(l, t, v, o, n) { need(arguments.length, 3, 'uniformMatrix4fv'); uniformArray(this, 'uniformMatrix4fv', l, 0x8B5C, 0, t, v, o, n); },

    vertexAttrib1f(i, x) { const st = S(this); need(arguments.length, 2, one(st, 'vertexAttrib1f')); if (!st.lost) native(st.id, OP.vertexAttrib, i >>> 0, 0, +x, 0, 0, 1); },
    vertexAttrib2f(i, x, y) { const st = S(this); need(arguments.length, 3, one(st, 'vertexAttrib2f')); if (!st.lost) native(st.id, OP.vertexAttrib, i >>> 0, 0, +x, +y, 0, 1); },
    vertexAttrib3f(i, x, y, z) { const st = S(this); need(arguments.length, 4, one(st, 'vertexAttrib3f')); if (!st.lost) native(st.id, OP.vertexAttrib, i >>> 0, 0, +x, +y, +z, 1); },
    vertexAttrib4f(i, x, y, z, w) { const st = S(this); need(arguments.length, 5, one(st, 'vertexAttrib4f')); if (!st.lost) native(st.id, OP.vertexAttrib, i >>> 0, 0, +x, +y, +z, +w); },
    vertexAttrib1fv(i, v) { vertexAttribArray(this, 'vertexAttrib1fv', i, v, 1); },
    vertexAttrib2fv(i, v) { vertexAttribArray(this, 'vertexAttrib2fv', i, v, 2); },
    vertexAttrib3fv(i, v) { vertexAttribArray(this, 'vertexAttrib3fv', i, v, 3); },
    vertexAttrib4fv(i, v) { vertexAttribArray(this, 'vertexAttrib4fv', i, v, 4); },

    // Overloads (WebGL 1's, and WebGL 2's by their arguments).
    bufferData(target, data, usage, srcOffset, length) {
      const st = S(this); const what = one(st, 'bufferData'); need(arguments.length, 3, what);
      target >>>= 0; usage >>>= 0;
      if (data === null || data === undefined) {
        if (!st.lost) native(st.id, OP.bufferData, target, -1, usage, null, 1, 0, 0);
        return;
      }
      if (typeof data !== 'object' || (!isView(data) && !isBuffer(data))) {
        const size = ll(data);
        if (!st.lost) native(st.id, OP.bufferData, target, size, usage, null, 1, 0, 0);
        return;
      }
      if (st.lost) return;
      data = bytesOf(data);
      if (isView(data) && st.version === 2 && arguments.length > 3) native(st.id, OP.bufferData, target, 0, usage, data, elemSize(data), ull(srcOffset), length >>> 0);
      else native(st.id, OP.bufferData, target, 0, usage, data, 1, 0, 0);
    },
    bufferSubData(target, offset, data, srcOffset, length) {
      const st = S(this); const what = one(st, 'bufferSubData'); need(arguments.length, 3, what);
      if (data === null || typeof data !== 'object' || (!isView(data) && !isBuffer(data))) throw new TypeError(`${what}: parameter 3 is not of type 'ArrayBuffer'.`);
      if (st.lost) return;
      data = bytesOf(data);
      if (isView(data) && st.version === 2 && arguments.length > 3) native(st.id, OP.bufferSubData, target >>> 0, ll(offset), data, elemSize(data), ull(srcOffset), length >>> 0);
      else native(st.id, OP.bufferSubData, target >>> 0, ll(offset), data, 1, 0, 0);
    },
    compressedTexImage2D(target, level, internalformat, width, height, border) {
      const st = S(this); need(arguments.length, 7, one(st, 'compressedTexImage2D'));
      if (!st.lost) native(st.id, OP.compressedTexImage, target >>> 0, level | 0, internalformat >>> 0, width | 0, height | 0, border | 0);
    },
    compressedTexSubImage2D(target, level, xoffset, yoffset, width, height, format) {
      const st = S(this); need(arguments.length, 8, one(st, 'compressedTexSubImage2D'));
      if (!st.lost) native(st.id, OP.compressedTexImage, target >>> 0, level | 0, format >>> 0, width | 0, height | 0, 0);
    },
    readPixels(x, y, width, height, format, type, dst, dstOffset) {
      const st = S(this); const what = one(st, 'readPixels'); need(arguments.length, 7, what);
      if (st.lost) return;
      const args = [x | 0, y | 0, width | 0, height | 0, format >>> 0, type >>> 0];
      if (dst !== null && typeof dst === 'object') {
        if (!isView(dst)) throw new TypeError(`${what}: parameter 7 is not of type 'ArrayBufferView'.`);
        native(st.id, OP.readPixels, ...args, dst, st.version === 2 ? ull(dstOffset) : 0);
      } else if (dst === null || dst === undefined || st.version === 1) {
        if (st.version === 1 && dst !== null && dst !== undefined) throw new TypeError(`${what}: parameter 7 is not of type 'ArrayBufferView'.`);
        jsError(st, 0x501);
      } else {
        native(st.id, OP.readPixels, ...args, null, ll(dst));
      }
    },
    texImage2D(target, level, internalformat, a, b, c, d, e, f, g) {
      const st = S(this); const what = one(st, 'texImage2D');
      const n = arguments.length;
      if (n !== 6 && n < 9) throw new TypeError(`${what}: No function was found that matched the signature provided.`);
      target >>>= 0; level |= 0; internalformat >>>= 0;
      if (n === 6) {
        if (!isSourceArg(c)) throw new TypeError(`${what}: The provided value is not of type '(HTMLCanvasElement or HTMLImageElement or HTMLVideoElement or ImageBitmap or ImageData or OffscreenCanvas or VideoFrame)'.`);
        texCall(st, 'texImage2D', 0, 2, target, level, internalformat, 0, 0, 0, 0, 0, 1, 0, a >>> 0, b >>> 0, c, 0, true);
        return;
      }
      const [w, h, border, format, type] = [a | 0, b | 0, c | 0, d >>> 0, e >>> 0];
      if (isSourceArg(f)) {
        if (st.version === 1) throw new TypeError(`${what}: parameter 9 is not of type 'ArrayBufferView'.`);
        texCall(st, 'texImage2D', 0, 2, target, level, internalformat, 0, 0, 0, w, h, 1, border, format, type, f, 0, true);
        return;
      }
      if (st.version === 1 && f !== null && f !== undefined && !isView(f)) throw new TypeError(`${what}: parameter 9 is not of type 'ArrayBufferView'.`);
      texCall(st, 'texImage2D', 0, 2, target, level, internalformat, 0, 0, 0, w, h, 1, border, format, type, f, n > 9 ? g : 0, false);
    },
    texSubImage2D(target, level, xoffset, yoffset, a, b, c, d, e, f) {
      const st = S(this); const what = one(st, 'texSubImage2D');
      const n = arguments.length;
      if (n !== 7 && n < 9) throw new TypeError(`${what}: No function was found that matched the signature provided.`);
      target >>>= 0; level |= 0; xoffset |= 0; yoffset |= 0;
      if (n === 7) {
        if (!isSourceArg(c)) throw new TypeError(`${what}: The provided value is not of type '(HTMLCanvasElement or HTMLImageElement or HTMLVideoElement or ImageBitmap or ImageData or OffscreenCanvas or VideoFrame)'.`);
        texCall(st, 'texSubImage2D', 1, 2, target, level, 0, xoffset, yoffset, 0, 0, 0, 1, 0, a >>> 0, b >>> 0, c, 0, true);
        return;
      }
      const [w, h, format, type] = [a | 0, b | 0, c >>> 0, d >>> 0];
      if (isSourceArg(e)) {
        if (st.version === 1) throw new TypeError(`${what}: parameter 9 is not of type 'ArrayBufferView'.`);
        texCall(st, 'texSubImage2D', 1, 2, target, level, 0, xoffset, yoffset, 0, w, h, 1, 0, format, type, e, 0, true);
        return;
      }
      if (st.version === 1 && e !== null && e !== undefined && !isView(e)) throw new TypeError(`${what}: parameter 9 is not of type 'ArrayBufferView'.`);
      texCall(st, 'texSubImage2D', 1, 2, target, level, 0, xoffset, yoffset, 0, w, h, 1, 0, format, type, e, n > 9 ? f : 0, false);
    },
  };
  function vertexAttribArray(gl, name, index, v, n) {
    const st = S(gl);
    need(2 - (v === undefined ? 1 : 0), 2, one(st, name));
    const a = f32(v, one(st, name), 2);
    if (st.lost) return;
    if (a.length < n) { jsError(st, 0x501); return; }
    native(st.id, OP.vertexAttrib, index >>> 0, 0, a[0], n > 1 ? a[1] : 0, n > 2 ? a[2] : 0, n > 3 ? a[3] : 1);
  }
  // ---- WebGL2RenderingContextBase's own methods (its overloads of WebGL 1's are in `base`). ----
  function uintSequence(v, what, i) { return sequence(v, what, i, (x) => x >>> 0); }
  const two = {
    copyBufferSubData(readTarget, writeTarget, readOffset, writeOffset, size) {
      const st = S2(this); need(arguments.length, 5, one(st, 'copyBufferSubData'));
      if (!st.lost) native(st.id, OP.copyBufferSubData, readTarget >>> 0, writeTarget >>> 0, ll(readOffset), ll(writeOffset), ll(size));
    },
    getBufferSubData(target, srcByteOffset, dstBuffer, dstOffset, length) {
      const st = S2(this); const what = one(st, 'getBufferSubData'); need(arguments.length, 3, what);
      const dst = bytesOf(viewArg(dstBuffer, what, 3, false));
      if (!st.lost) native(st.id, OP.getBufferSubData, target >>> 0, ll(srcByteOffset), dst, elemSize(dst), ull(dstOffset), length >>> 0);
    },
    blitFramebuffer(sx0, sy0, sx1, sy1, dx0, dy0, dx1, dy1, mask, filter) {
      const st = S2(this); need(arguments.length, 10, one(st, 'blitFramebuffer'));
      if (st.lost) return;
      native(st.id, OP.blitFramebuffer, sx0 | 0, sy0 | 0, sx1 | 0, sy1 | 0, dx0 | 0, dy0 | 0, dx1 | 0, dy1 | 0, mask >>> 0, filter >>> 0);
      dirty(st);
    },
    framebufferTextureLayer(target, attachment, texture, level, layer) {
      const st = S2(this); const what = one(st, 'framebufferTextureLayer'); need(arguments.length, 5, what);
      const id = idOf(st, texture, WebGLTexture, what, 3);
      if (!st.lost) native(st.id, OP.framebufferTextureLayer, target >>> 0, attachment >>> 0, id, level | 0, layer | 0);
    },
    invalidateFramebuffer(target, attachments) {
      const st = S2(this); const what = one(st, 'invalidateFramebuffer'); need(arguments.length, 2, what);
      const list = uintSequence(attachments, what, 2);
      if (!st.lost) native(st.id, OP.invalidateFramebuffer, target >>> 0, 0, 0, 0, 0, 0, ...list);
    },
    invalidateSubFramebuffer(target, attachments, x, y, width, height) {
      const st = S2(this); const what = one(st, 'invalidateSubFramebuffer'); need(arguments.length, 6, what);
      const list = uintSequence(attachments, what, 2);
      if (!st.lost) native(st.id, OP.invalidateFramebuffer, target >>> 0, 1, x | 0, y | 0, width | 0, height | 0, ...list);
    },
    readBuffer(src) { const st = S2(this); need(arguments.length, 1, one(st, 'readBuffer')); if (!st.lost) native(st.id, OP.readBuffer, src >>> 0); },
    getInternalformatParameter(target, internalformat, pname) {
      const st = S2(this); need(arguments.length, 3, one(st, 'getInternalformatParameter'));
      if (st.lost) return null;
      const r = native(st.id, OP.getInternalformatParameter, target >>> 0, internalformat >>> 0, pname >>> 0);
      return Array.isArray(r) ? new Int32Array(r) : null;
    },
    renderbufferStorageMultisample(target, samples, internalformat, width, height) {
      const st = S2(this); need(arguments.length, 5, one(st, 'renderbufferStorageMultisample'));
      if (!st.lost) native(st.id, OP.renderbufferStorage, target >>> 0, samples | 0, internalformat >>> 0, width | 0, height | 0);
    },
    texStorage2D(target, levels, internalformat, width, height) {
      const st = S2(this); need(arguments.length, 5, one(st, 'texStorage2D'));
      if (!st.lost) native(st.id, OP.texStorage, target >>> 0, levels | 0, internalformat >>> 0, width | 0, height | 0, 1);
    },
    texStorage3D(target, levels, internalformat, width, height, depth) {
      const st = S2(this); need(arguments.length, 6, one(st, 'texStorage3D'));
      if (!st.lost) native(st.id, OP.texStorage, target >>> 0, levels | 0, internalformat >>> 0, width | 0, height | 0, depth | 0);
    },
    texImage3D(target, level, internalformat, width, height, depth, border, format, type, src, srcOffset) {
      const st = S2(this); need(arguments.length, 10, one(st, 'texImage3D'));
      texCall(st, 'texImage3D', 0, 3, target >>> 0, level | 0, internalformat >>> 0, 0, 0, 0, width | 0, height | 0, depth | 0, border | 0,
        format >>> 0, type >>> 0, src, srcOffset, isSourceArg(src));
    },
    texSubImage3D(target, level, xoffset, yoffset, zoffset, width, height, depth, format, type, src, srcOffset) {
      const st = S2(this); need(arguments.length, 11, one(st, 'texSubImage3D'));
      texCall(st, 'texSubImage3D', 1, 3, target >>> 0, level | 0, 0, xoffset | 0, yoffset | 0, zoffset | 0, width | 0, height | 0, depth | 0, 0,
        format >>> 0, type >>> 0, src, srcOffset, isSourceArg(src));
    },
    copyTexSubImage3D(target, level, xoffset, yoffset, zoffset, x, y, width, height) {
      const st = S2(this); need(arguments.length, 9, one(st, 'copyTexSubImage3D'));
      if (!st.lost) native(st.id, OP.copyTexSubImage, target >>> 0, level | 0, xoffset | 0, yoffset | 0, zoffset | 0, x | 0, y | 0, width | 0, height | 0, 3);
    },
    compressedTexImage3D(target, level, internalformat, width, height, depth, border) {
      const st = S2(this); need(arguments.length, 8, one(st, 'compressedTexImage3D'));
      if (!st.lost) native(st.id, OP.compressedTexImage, target >>> 0, level | 0, internalformat >>> 0, width | 0, height | 0, border | 0);
    },
    compressedTexSubImage3D(target, level, xoffset, yoffset, zoffset, width, height, depth, format) {
      const st = S2(this); need(arguments.length, 10, one(st, 'compressedTexSubImage3D'));
      if (!st.lost) native(st.id, OP.compressedTexImage, target >>> 0, level | 0, format >>> 0, width | 0, height | 0, 0);
    },
    getFragDataLocation(program, name) {
      const st = S2(this); const what = one(st, 'getFragDataLocation'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (st.lost) return -1;
      return num(native(st.id, OP.getFragDataLocation, p, String(name))) ?? -1;
    },

    uniform1ui(l, x) { need(arguments.length, 2, 'uniform1ui'); S2(this); uniformScalars(this, 'uniform1ui', l, 0x1405, 2, 1, x >>> 0, 0, 0, 0); },
    uniform2ui(l, x, y) { need(arguments.length, 3, 'uniform2ui'); S2(this); uniformScalars(this, 'uniform2ui', l, 0x8DC6, 2, 2, x >>> 0, y >>> 0, 0, 0); },
    uniform3ui(l, x, y, z) { need(arguments.length, 4, 'uniform3ui'); S2(this); uniformScalars(this, 'uniform3ui', l, 0x8DC7, 2, 3, x >>> 0, y >>> 0, z >>> 0, 0); },
    uniform4ui(l, x, y, z, w) { need(arguments.length, 5, 'uniform4ui'); S2(this); uniformScalars(this, 'uniform4ui', l, 0x8DC8, 2, 4, x >>> 0, y >>> 0, z >>> 0, w >>> 0); },
    uniform1uiv(l, v, o, n) { need(arguments.length, 2, 'uniform1uiv'); S2(this); uniformArray(this, 'uniform1uiv', l, 0x1405, 2, false, v, o, n); },
    uniform2uiv(l, v, o, n) { need(arguments.length, 2, 'uniform2uiv'); S2(this); uniformArray(this, 'uniform2uiv', l, 0x8DC6, 2, false, v, o, n); },
    uniform3uiv(l, v, o, n) { need(arguments.length, 2, 'uniform3uiv'); S2(this); uniformArray(this, 'uniform3uiv', l, 0x8DC7, 2, false, v, o, n); },
    uniform4uiv(l, v, o, n) { need(arguments.length, 2, 'uniform4uiv'); S2(this); uniformArray(this, 'uniform4uiv', l, 0x8DC8, 2, false, v, o, n); },
    uniformMatrix2x3fv(l, t, v, o, n) { need(arguments.length, 3, 'uniformMatrix2x3fv'); S2(this); uniformArray(this, 'uniformMatrix2x3fv', l, 0x8B65, 0, t, v, o, n); },
    uniformMatrix3x2fv(l, t, v, o, n) { need(arguments.length, 3, 'uniformMatrix3x2fv'); S2(this); uniformArray(this, 'uniformMatrix3x2fv', l, 0x8B67, 0, t, v, o, n); },
    uniformMatrix2x4fv(l, t, v, o, n) { need(arguments.length, 3, 'uniformMatrix2x4fv'); S2(this); uniformArray(this, 'uniformMatrix2x4fv', l, 0x8B66, 0, t, v, o, n); },
    uniformMatrix4x2fv(l, t, v, o, n) { need(arguments.length, 3, 'uniformMatrix4x2fv'); S2(this); uniformArray(this, 'uniformMatrix4x2fv', l, 0x8B69, 0, t, v, o, n); },
    uniformMatrix3x4fv(l, t, v, o, n) { need(arguments.length, 3, 'uniformMatrix3x4fv'); S2(this); uniformArray(this, 'uniformMatrix3x4fv', l, 0x8B68, 0, t, v, o, n); },
    uniformMatrix4x3fv(l, t, v, o, n) { need(arguments.length, 3, 'uniformMatrix4x3fv'); S2(this); uniformArray(this, 'uniformMatrix4x3fv', l, 0x8B6A, 0, t, v, o, n); },

    vertexAttribI4i(i, x, y, z, w) { const st = S2(this); need(arguments.length, 5, one(st, 'vertexAttribI4i')); if (!st.lost) native(st.id, OP.vertexAttrib, i >>> 0, 1, x | 0, y | 0, z | 0, w | 0); },
    vertexAttribI4ui(i, x, y, z, w) { const st = S2(this); need(arguments.length, 5, one(st, 'vertexAttribI4ui')); if (!st.lost) native(st.id, OP.vertexAttrib, i >>> 0, 2, x >>> 0, y >>> 0, z >>> 0, w >>> 0); },
    vertexAttribI4iv(i, v) {
      const st = S2(this); const what = one(st, 'vertexAttribI4iv'); need(arguments.length, 2, what);
      const a = i32(v, what, 2);
      if (st.lost) return;
      if (a.length < 4) { jsError(st, 0x501); return; }
      native(st.id, OP.vertexAttrib, i >>> 0, 1, a[0], a[1], a[2], a[3]);
    },
    vertexAttribI4uiv(i, v) {
      const st = S2(this); const what = one(st, 'vertexAttribI4uiv'); need(arguments.length, 2, what);
      const a = u32(v, what, 2);
      if (st.lost) return;
      if (a.length < 4) { jsError(st, 0x501); return; }
      native(st.id, OP.vertexAttrib, i >>> 0, 2, a[0], a[1], a[2], a[3]);
    },
    vertexAttribIPointer(index, size, type, stride, offset) {
      const st = S2(this); need(arguments.length, 5, one(st, 'vertexAttribIPointer'));
      if (!st.lost) native(st.id, OP.vertexAttribPointer, index >>> 0, size | 0, type >>> 0, 0, stride | 0, ll(offset), 1);
    },
    vertexAttribDivisor(index, divisor) {
      const st = S2(this); need(arguments.length, 2, one(st, 'vertexAttribDivisor'));
      if (!st.lost) native(st.id, OP.vertexAttribDivisor, index >>> 0, divisor >>> 0);
    },
    drawArraysInstanced(mode, first, count, instanceCount) {
      const st = S2(this); need(arguments.length, 4, one(st, 'drawArraysInstanced'));
      if (st.lost) return;
      native(st.id, OP.drawArrays, mode >>> 0, first | 0, count | 0, instanceCount | 0);
      dirty(st);
    },
    drawElementsInstanced(mode, count, type, offset, instanceCount) {
      const st = S2(this); need(arguments.length, 5, one(st, 'drawElementsInstanced'));
      if (st.lost) return;
      native(st.id, OP.drawElements, mode >>> 0, count | 0, type >>> 0, ll(offset), instanceCount | 0);
      dirty(st);
    },
    drawRangeElements(mode, start, end, count, type, offset) {
      const st = S2(this); need(arguments.length, 6, one(st, 'drawRangeElements'));
      if (st.lost) return;
      native(st.id, OP.drawElements, mode >>> 0, count | 0, type >>> 0, ll(offset), -1, start >>> 0, end >>> 0);
      dirty(st);
    },
    drawBuffers(buffers) {
      const st = S2(this); const what = one(st, 'drawBuffers'); need(arguments.length, 1, what);
      const list = uintSequence(buffers, what, 1);
      if (!st.lost) native(st.id, OP.drawBuffers, ...list);
    },
    clearBufferfv(buffer, drawbuffer, values, srcOffset) {
      const st = S2(this); const what = one(st, 'clearBufferfv'); need(arguments.length, 3, what);
      const v = f32(values, what, 3);
      if (st.lost) return;
      native(st.id, OP.clearBuffer, 0, buffer >>> 0, drawbuffer | 0, v, ull(srcOffset), 0, 0);
      dirty(st);
    },
    clearBufferiv(buffer, drawbuffer, values, srcOffset) {
      const st = S2(this); const what = one(st, 'clearBufferiv'); need(arguments.length, 3, what);
      const v = i32(values, what, 3);
      if (st.lost) return;
      native(st.id, OP.clearBuffer, 1, buffer >>> 0, drawbuffer | 0, v, ull(srcOffset), 0, 0);
      dirty(st);
    },
    clearBufferuiv(buffer, drawbuffer, values, srcOffset) {
      const st = S2(this); const what = one(st, 'clearBufferuiv'); need(arguments.length, 3, what);
      const v = u32(values, what, 3);
      if (st.lost) return;
      native(st.id, OP.clearBuffer, 2, buffer >>> 0, drawbuffer | 0, v, ull(srcOffset), 0, 0);
      dirty(st);
    },
    clearBufferfi(buffer, drawbuffer, depth, stencil) {
      const st = S2(this); need(arguments.length, 4, one(st, 'clearBufferfi'));
      if (st.lost) return;
      native(st.id, OP.clearBuffer, 3, buffer >>> 0, drawbuffer | 0, null, 0, +depth, stencil | 0);
      dirty(st);
    },

    createQuery() { S2(this); return createCall(this, WebGLQuery, K.query); },
    deleteQuery(v) { S2(this); deleteCall(this, v, WebGLQuery, 'deleteQuery'); },
    isQuery(v) { S2(this); return isCall(this, v, WebGLQuery, 'isQuery'); },
    beginQuery(target, query) {
      const st = S2(this); const what = one(st, 'beginQuery'); need(arguments.length, 2, what);
      const id = requiredId(st, query, WebGLQuery, what, 2);
      if (!st.lost) native(st.id, OP.beginQuery, target >>> 0, id);
    },
    endQuery(target) { const st = S2(this); need(arguments.length, 1, one(st, 'endQuery')); if (!st.lost) native(st.id, OP.endQuery, target >>> 0); },
    getQuery(target, pname) {
      const st = S2(this); need(arguments.length, 2, one(st, 'getQuery'));
      if (st.lost) return null;
      return objectOf(st, num(native(st.id, OP.getQuery, target >>> 0, pname >>> 0)));
    },
    getQueryParameter(query, pname) {
      const st = S2(this); const what = one(st, 'getQueryParameter'); need(arguments.length, 2, what);
      const id = requiredId(st, query, WebGLQuery, what, 1);
      if (st.lost) return null;
      const r = num(native(st.id, OP.getQueryParameter, id, pname >>> 0));
      if (r === null || r === undefined) return null;
      return (pname >>> 0) === 0x8867 ? !!r : r;
    },

    createSampler() { S2(this); return createCall(this, WebGLSampler, K.sampler); },
    deleteSampler(v) { S2(this); deleteCall(this, v, WebGLSampler, 'deleteSampler'); },
    isSampler(v) { S2(this); return isCall(this, v, WebGLSampler, 'isSampler'); },
    bindSampler(unit, sampler) {
      const st = S2(this); const what = one(st, 'bindSampler'); need(arguments.length, 2, what);
      const id = idOf(st, sampler, WebGLSampler, what, 2);
      if (!st.lost) native(st.id, OP.bindSampler, unit >>> 0, id);
    },
    samplerParameteri(sampler, pname, param) {
      const st = S2(this); const what = one(st, 'samplerParameteri'); need(arguments.length, 3, what);
      const id = requiredId(st, sampler, WebGLSampler, what, 1);
      if (!st.lost) native(st.id, OP.samplerParameter, id, pname >>> 0, param | 0);
    },
    samplerParameterf(sampler, pname, param) {
      const st = S2(this); const what = one(st, 'samplerParameterf'); need(arguments.length, 3, what);
      const id = requiredId(st, sampler, WebGLSampler, what, 1);
      if (!st.lost) native(st.id, OP.samplerParameter, id, pname >>> 0, +param);
    },
    getSamplerParameter(sampler, pname) {
      const st = S2(this); const what = one(st, 'getSamplerParameter'); need(arguments.length, 2, what);
      const id = requiredId(st, sampler, WebGLSampler, what, 1);
      if (st.lost) return null;
      return num(native(st.id, OP.getSamplerParameter, id, pname >>> 0)) ?? null;
    },

    fenceSync(condition, flags) {
      const st = S2(this); need(arguments.length, 2, one(st, 'fenceSync'));
      if (st.lost) return null;
      return created(st, WebGLSync, K.sync, num(native(st.id, OP.fenceSync, condition >>> 0, flags >>> 0)));
    },
    isSync(v) { S2(this); return isCall(this, v, WebGLSync, 'isSync'); },
    deleteSync(v) { S2(this); deleteCall(this, v, WebGLSync, 'deleteSync'); },
    clientWaitSync(sync, flags, timeout) {
      const st = S2(this); const what = one(st, 'clientWaitSync'); need(arguments.length, 3, what);
      const id = requiredId(st, sync, WebGLSync, what, 1);
      if (st.lost) return 0x911D;
      return num(native(st.id, OP.clientWaitSync, id, flags >>> 0, ll(timeout))) ?? 0x911D;
    },
    waitSync(sync, flags, timeout) {
      const st = S2(this); const what = one(st, 'waitSync'); need(arguments.length, 3, what);
      const id = requiredId(st, sync, WebGLSync, what, 1);
      if (!st.lost) native(st.id, OP.waitSync, id, flags >>> 0, ll(timeout));
    },
    getSyncParameter(sync, pname) {
      const st = S2(this); const what = one(st, 'getSyncParameter'); need(arguments.length, 2, what);
      const id = requiredId(st, sync, WebGLSync, what, 1);
      if (st.lost) return null;
      return num(native(st.id, OP.getSyncParameter, id, pname >>> 0)) ?? null;
    },

    createTransformFeedback() { S2(this); return createCall(this, WebGLTransformFeedback, K.tf); },
    deleteTransformFeedback(v) { S2(this); deleteCall(this, v, WebGLTransformFeedback, 'deleteTransformFeedback'); },
    isTransformFeedback(v) { S2(this); return isCall(this, v, WebGLTransformFeedback, 'isTransformFeedback'); },
    bindTransformFeedback(target, tf) {
      const st = S2(this); const what = one(st, 'bindTransformFeedback'); need(arguments.length, 2, what);
      const id = idOf(st, tf, WebGLTransformFeedback, what, 2);
      if (!st.lost) native(st.id, OP.bindTransformFeedback, target >>> 0, id);
    },
    beginTransformFeedback(primitiveMode) { const st = S2(this); need(arguments.length, 1, one(st, 'beginTransformFeedback')); if (!st.lost) native(st.id, OP.transformFeedback, 1, primitiveMode >>> 0); },
    endTransformFeedback() { const st = S2(this); if (!st.lost) native(st.id, OP.transformFeedback, 2, 0); },
    pauseTransformFeedback() { const st = S2(this); if (!st.lost) native(st.id, OP.transformFeedback, 3, 0); },
    resumeTransformFeedback() { const st = S2(this); if (!st.lost) native(st.id, OP.transformFeedback, 4, 0); },
    transformFeedbackVaryings(program, varyings, bufferMode) {
      const st = S2(this); const what = one(st, 'transformFeedbackVaryings'); need(arguments.length, 3, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      const names = sequence(varyings, what, 2, String);
      if (!st.lost) native(st.id, OP.transformFeedbackVaryings, p, bufferMode >>> 0, ...names);
    },
    getTransformFeedbackVarying(program, index) {
      const st = S2(this); const what = one(st, 'getTransformFeedbackVarying'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (st.lost) return null;
      return activeInfo(native(st.id, OP.getTransformFeedbackVarying, p, index >>> 0));
    },

    bindBufferBase(target, index, buffer) {
      const st = S2(this); const what = one(st, 'bindBufferBase'); need(arguments.length, 3, what);
      const id = idOf(st, buffer, WebGLBuffer, what, 3);
      if (!st.lost) native(st.id, OP.bindBufferBase, target >>> 0, index >>> 0, id);
    },
    bindBufferRange(target, index, buffer, offset, size) {
      const st = S2(this); const what = one(st, 'bindBufferRange'); need(arguments.length, 5, what);
      const id = idOf(st, buffer, WebGLBuffer, what, 3);
      if (!st.lost) native(st.id, OP.bindBufferRange, target >>> 0, index >>> 0, id, ll(offset), ll(size));
    },
    getIndexedParameter(target, index) {
      const st = S2(this); need(arguments.length, 2, one(st, 'getIndexedParameter'));
      if (st.lost) return null;
      target >>>= 0;
      const r = native(st.id, OP.getIndexedParameter, target, index >>> 0);
      if (target === 0x8C8F || target === 0x8A28) return objectOf(st, num(r));
      return num(r) ?? null;
    },
    getUniformIndices(program, uniformNames) {
      const st = S2(this); const what = one(st, 'getUniformIndices'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      const names = sequence(uniformNames, what, 2, String);
      if (st.lost) return null;
      const r = native(st.id, OP.getUniformIndices, p, ...names);
      return Array.isArray(r) ? r.slice() : null;
    },
    getActiveUniforms(program, uniformIndices, pname) {
      const st = S2(this); const what = one(st, 'getActiveUniforms'); need(arguments.length, 3, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      const list = uintSequence(uniformIndices, what, 2);
      if (st.lost) return null;
      pname >>>= 0;
      const r = native(st.id, OP.getActiveUniforms, p, pname, ...list);
      if (!Array.isArray(r)) return null;
      return pname === 0x8A3E ? r.map(Boolean) : r.slice();
    },
    getUniformBlockIndex(program, uniformBlockName) {
      const st = S2(this); const what = one(st, 'getUniformBlockIndex'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (st.lost) return 0xFFFFFFFF;
      return num(native(st.id, OP.getUniformBlockIndex, p, String(uniformBlockName))) ?? 0xFFFFFFFF;
    },
    getActiveUniformBlockParameter(program, uniformBlockIndex, pname) {
      const st = S2(this); const what = one(st, 'getActiveUniformBlockParameter'); need(arguments.length, 3, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (st.lost) return null;
      pname >>>= 0;
      const r = native(st.id, OP.getActiveUniformBlockParameter, p, uniformBlockIndex >>> 0, pname);
      if (pname === 0x8A43) return Array.isArray(r) ? new Uint32Array(r) : null;
      if (typeof r === 'boolean') return r;
      return num(r) ?? null;
    },
    getActiveUniformBlockName(program, uniformBlockIndex) {
      const st = S2(this); const what = one(st, 'getActiveUniformBlockName'); need(arguments.length, 2, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (st.lost) return null;
      const r = native(st.id, OP.getActiveUniformBlockName, p, uniformBlockIndex >>> 0);
      return typeof r === 'string' ? r : null;
    },
    uniformBlockBinding(program, uniformBlockIndex, uniformBlockBinding) {
      const st = S2(this); const what = one(st, 'uniformBlockBinding'); need(arguments.length, 3, what);
      const p = requiredId(st, program, WebGLProgram, what, 1);
      if (!st.lost) native(st.id, OP.uniformBlockBinding, p, uniformBlockIndex >>> 0, uniformBlockBinding >>> 0);
    },

    createVertexArray() { S2(this); return createCall(this, WebGLVertexArrayObject, K.vao); },
    deleteVertexArray(v) { S2(this); deleteCall(this, v, WebGLVertexArrayObject, 'deleteVertexArray'); },
    isVertexArray(v) { S2(this); return isCall(this, v, WebGLVertexArrayObject, 'isVertexArray'); },
    bindVertexArray(v) {
      const st = S2(this); const what = one(st, 'bindVertexArray'); need(arguments.length, 1, what);
      const id = idOf(st, v, WebGLVertexArrayObject, what, 1);
      if (!st.lost) native(st.id, OP.bindVertexArray, id);
    },
  };

  // ---- Extensions (getExtension): one object an extension a context, its constants on its prototype (no interface
  // object, as their IDL says). Only what the front end checks and the executor does is offered (front.rs: FRONT). ----
  const extState = (o) => {
    const v = Slot.of(o);
    if (!v || !v.ext) throw new TypeError('Illegal invocation');
    return v.st;
  };
  const drawBuffersConstants = [['MAX_COLOR_ATTACHMENTS_WEBGL', 0x8CDF], ['MAX_DRAW_BUFFERS_WEBGL', 0x8824]];
  for (let i = 0; i < 16; i++) drawBuffersConstants.push([`COLOR_ATTACHMENT${i}_WEBGL`, 0x8CE0 + i], [`DRAW_BUFFER${i}_WEBGL`, 0x8825 + i]);
  const EXT_CONSTANTS = {
    ANGLE_instanced_arrays: [['VERTEX_ATTRIB_ARRAY_DIVISOR_ANGLE', 0x88FE]],
    EXT_blend_minmax: [['MIN_EXT', 0x8007], ['MAX_EXT', 0x8008]],
    EXT_color_buffer_half_float: [['RGBA16F_EXT', 0x881A], ['RGB16F_EXT', 0x881B], ['FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE_EXT', 0x8211], ['UNSIGNED_NORMALIZED_EXT', 0x8C17]],
    EXT_sRGB: [['SRGB_EXT', 0x8C40], ['SRGB_ALPHA_EXT', 0x8C42], ['SRGB8_ALPHA8_EXT', 0x8C43], ['FRAMEBUFFER_ATTACHMENT_COLOR_ENCODING_EXT', 0x8210]],
    EXT_texture_filter_anisotropic: [['TEXTURE_MAX_ANISOTROPY_EXT', 0x84FE], ['MAX_TEXTURE_MAX_ANISOTROPY_EXT', 0x84FF]],
    KHR_parallel_shader_compile: [['COMPLETION_STATUS_KHR', 0x91B1]],
    OES_standard_derivatives: [['FRAGMENT_SHADER_DERIVATIVE_HINT_OES', 0x8B8B]],
    OES_texture_half_float: [['HALF_FLOAT_OES', 0x8D61]],
    OES_vertex_array_object: [['VERTEX_ARRAY_BINDING_OES', 0x85B5]],
    WEBGL_color_buffer_float: [['RGBA32F_EXT', 0x8814], ['FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE_EXT', 0x8211], ['UNSIGNED_NORMALIZED_EXT', 0x8C17]],
    WEBGL_debug_renderer_info: [['UNMASKED_VENDOR_WEBGL', 0x9245], ['UNMASKED_RENDERER_WEBGL', 0x9246]],
    WEBGL_depth_texture: [['UNSIGNED_INT_24_8_WEBGL', 0x84FA]],
    WEBGL_draw_buffers: drawBuffersConstants,
  };
  const EXT_METHODS = {
    ANGLE_instanced_arrays: {
      drawArraysInstancedANGLE(mode, first, count, primcount) {
        const st = extState(this);
        if (st.lost) return;
        native(st.id, OP.drawArrays, mode >>> 0, first | 0, count | 0, primcount | 0);
        dirty(st);
      },
      drawElementsInstancedANGLE(mode, count, type, offset, primcount) {
        const st = extState(this);
        if (st.lost) return;
        native(st.id, OP.drawElements, mode >>> 0, count | 0, type >>> 0, ll(offset), primcount | 0);
        dirty(st);
      },
      vertexAttribDivisorANGLE(index, divisor) { const st = extState(this); if (!st.lost) native(st.id, OP.vertexAttribDivisor, index >>> 0, divisor >>> 0); },
    },
    OES_vertex_array_object: {
      createVertexArrayOES() {
        const st = extState(this);
        if (st.lost) return null;
        return created(st, WebGLVertexArrayObjectOES, K.vao, native(st.id, OP.createObject, K.vao));
      },
      deleteVertexArrayOES(v) {
        const st = extState(this);
        if (v === null || v === undefined) return;
        const id = idOf(st, v, WebGLVertexArrayObjectOES, 'deleteVertexArrayOES', 1);
        if (st.lost) return;
        native(st.id, OP.deleteObject, K.vao, id);
        if (id !== FOREIGN) Slot.of(v).deleted = true;
      },
      isVertexArrayOES(v) {
        const st = extState(this);
        if (v === null || v === undefined) return false;
        const id = idOf(st, v, WebGLVertexArrayObjectOES, 'isVertexArrayOES', 1);
        return !st.lost && id !== FOREIGN && native(st.id, OP.isObject, K.vao, id) === true;
      },
      bindVertexArrayOES(v) {
        const st = extState(this);
        const id = idOf(st, v, WebGLVertexArrayObjectOES, 'bindVertexArrayOES', 1);
        if (!st.lost) native(st.id, OP.bindVertexArray, id);
      },
    },
    WEBGL_draw_buffers: {
      drawBuffersWEBGL(buffers) {
        const st = extState(this);
        const list = uintSequence(buffers, 'drawBuffersWEBGL', 1);
        if (!st.lost) native(st.id, OP.drawBuffers, ...list);
      },
    },
    WEBGL_lose_context: {
      loseContext() {
        const st = extState(this);
        if (st.lost || st.destroyed) return;
        native(st.id, OP.lose);
        lose(st, true);
      },
      restoreContext() {
        const st = extState(this);
        if (!st.lost || !st.restoreAllowed || !st.simulated) { jsError(st, 0x502); return; }
        if (st.restoring) return;
        st.restoring = true;
        queueTask(() => { st.restoring = false; restore(st); });
      },
    },
  };
  const extProtos = new Map();
  function makeExtension(st, name) {
    let proto = extProtos.get(name);
    if (!proto) {
      proto = {};
      if (EXT_METHODS[name]) Object.defineProperties(proto, Object.getOwnPropertyDescriptors(EXT_METHODS[name]));
      putConstants(proto, EXT_CONSTANTS[name] || []);
      Object.defineProperty(proto, Symbol.toStringTag, { value: name, configurable: true });
      extProtos.set(name, proto);
    }
    const o = Object.create(proto);
    new Slot(o, { ext: true, st, name });
    return o;
  }

  // ---- The contexts' interfaces (WebGL 2's does not inherit WebGL 1's: both take WebGLRenderingContextBase). ----
  class WebGLRenderingContext { constructor() { throw new TypeError(ILLEGAL); } }
  class WebGL2RenderingContext { constructor() { throw new TypeError(ILLEGAL); } }
  Object.defineProperties(WebGLRenderingContext.prototype, Object.getOwnPropertyDescriptors(base));
  Object.defineProperties(WebGL2RenderingContext.prototype, Object.getOwnPropertyDescriptors(base));
  Object.defineProperties(WebGL2RenderingContext.prototype, Object.getOwnPropertyDescriptors(two));
  putConstants(WebGLRenderingContext, oneConstants);
  putConstants(WebGLRenderingContext.prototype, oneConstants);
  putConstants(WebGL2RenderingContext, twoConstants);
  putConstants(WebGL2RenderingContext.prototype, twoConstants);
  const tag = (c, name) => Object.defineProperty(c.prototype, Symbol.toStringTag, { value: name, configurable: true });
  tag(WebGLRenderingContext, 'WebGLRenderingContext');
  tag(WebGL2RenderingContext, 'WebGL2RenderingContext');
  for (const c of [WebGLObject, WebGLBuffer, WebGLTexture, WebGLRenderbuffer, WebGLFramebuffer, WebGLProgram, WebGLShader, WebGLVertexArrayObject,
    WebGLVertexArrayObjectOES, WebGLSampler, WebGLQuery, WebGLTransformFeedback, WebGLSync, WebGLUniformLocation, WebGLActiveInfo,
    WebGLShaderPrecisionFormat]) tag(c, c.name);

  // (an event interface of 05-events.js's: its init's statusMessage, a string)
  const WebGLContextEvent = deps.eventInterface('WebGLContextEvent', Event, { statusMessage: '' });

  // ---- A context's life: made for a canvas, its pixels given at the end of a call, lost, restored, destroyed. ----
  const shownStates = new Set(); // contexts shown since the last frame's end (cleared then unless preserved)
  // The drawing buffer's pixels (straight RGBA), made again when its size changed. (The page's own, which it may read:
  // WebGL takes no other site's picture, domPixels. 0864-canvas.js, Pixels.)
  function pixelsOf(st) {
    const n = st.w * st.h * 4;
    if (!st.px || st.px.length !== n) { // (pixels: WebGL's own)
      st.px = null;
      if (!n) return null;
      try { st.px = new Uint8ClampedArray(n); } catch { return null; } // (pixels: WebGL's own)
    }
    return st.px;
  }
  // Room for the mark of a texture that stands for the pixels (shared.rs: ROOM bytes); null for an empty canvas.
  function markOf(st) {
    if (!st.w || !st.h) return null;
    if (st.w * st.h * 4 === 64) return pixelsOf(st);
    return st.mark || (st.mark = new Uint8ClampedArray(64)); // (pixels: WebGL's own)
  }
  // The drawing buffer at the canvas's size (smaller when memory bounded it: nearest pixel).
  function canvasPixels(st, px) {
    const [cw, ch] = sizeOf(st.slot);
    if (cw === st.w && ch === st.h) return px;
    let opx;
    try { opx = new Uint8ClampedArray(cw * ch * 4); } catch { return null; } // (pixels: WebGL's own)
    const spx32 = new Uint32Array(px.buffer, px.byteOffset, px.length >> 2); // (pixels: WebGL's own)
    const opx32 = new Uint32Array(opx.buffer); // (pixels: WebGL's own)
    for (let y = 0; y < ch; y++) {
      const row = Math.min(st.h - 1, Math.floor((y * st.h) / ch)) * st.w;
      for (let x = 0; x < cw; x++) opx32[y * cw + x] = spx32[row + Math.min(st.w - 1, Math.floor((x * st.w) / cw))];
    }
    return opx;
  }
  // WebGLContextAttributes, read as Web IDL reads a dictionary (its members in order, each once).
  function attributesOf(o) {
    if (o !== null && o !== undefined && typeof o !== 'object' && typeof o !== 'function') throw new TypeError("Failed to execute 'getContext' on 'HTMLCanvasElement': The provided value is not of type 'WebGLContextAttributes'.");
    const d = o === null || o === undefined ? {} : o;
    const flag = (v, dflt) => (v === undefined ? dflt : !!v);
    const alpha = flag(d.alpha, true);
    const antialias = flag(d.antialias, true);
    const depth = flag(d.depth, true);
    const desynchronized = flag(d.desynchronized, false);
    const failIfMajorPerformanceCaveat = flag(d.failIfMajorPerformanceCaveat, false);
    let powerPreference = d.powerPreference === undefined ? 'default' : String(d.powerPreference);
    if (powerPreference !== 'default' && powerPreference !== 'low-power' && powerPreference !== 'high-performance') {
      throw new TypeError(`Failed to execute 'getContext' on 'HTMLCanvasElement': The provided value '${powerPreference}' is not a valid enum value of type WebGLPowerPreference.`);
    }
    const premultipliedAlpha = flag(d.premultipliedAlpha, true);
    const preserveDrawingBuffer = flag(d.preserveDrawingBuffer, false);
    const stencil = flag(d.stencil, false);
    const xrCompatible = flag(d.xrCompatible, false);
    return { alpha, antialias, depth, desynchronized, failIfMajorPerformanceCaveat, powerPreference, premultipliedAlpha, preserveDrawingBuffer, stencil, xrCompatible };
  }
  // A new context for a canvas (`slot`: its slots in 0864-canvas.js, given its `gl` handle here), or null when none can
  // be made (no executor on this system, no memory left): then a webglcontextcreationerror at the canvas.
  function create(slot, canvas, version, options) {
    const attrs = attributesOf(options);
    const [cw, ch] = sizeOf(slot);
    const r = native(0, OP.create, cw, ch, version, attrs.alpha ? 1 : 0, attrs.depth ? 1 : 0, attrs.stencil ? 1 : 0, attrs.antialias ? 1 : 0,
      attrs.premultipliedAlpha ? 1 : 0, attrs.preserveDrawingBuffer ? 1 : 0);
    if (!Array.isArray(r)) {
      fireEvent(canvas, new WebGLContextEvent('webglcontextcreationerror', { statusMessage: 'Could not create a WebGL context.' }));
      return null;
    }
    // The oldest context of the page, lost to make room (16 at most): its page is told so.
    if (r[1]) {
      const old = byId.get(r[1]);
      const ost = old && old.deref();
      if (ost) lose(ost, true);
    }
    const gl = Object.create((version === 2 ? WebGL2RenderingContext : WebGLRenderingContext).prototype);
    const st = { __proto__: null, id: r[0], version, ref: new WeakRef(gl), slot, canvas, attrs, lost: false, destroyed: false, lostTold: false, simulated: false,
      restoreAllowed: false, restoring: false, gen: 0, objs: new Map(), unnamed: new Set(), frames: 0, exts: new Map(), errors: [], w: 0, h: 0, px: null, mark: null, marked: false,
      colorSpace: 'srgb', unpackColorSpace: 'srgb', fs: new Float32Array(4), is: new Int32Array(4), us: new Uint32Array(4) };
    new Slot(gl, st);
    const d = native(st.id, OP.drawingSize);
    if (Array.isArray(d)) { st.w = d[0]; st.h = d[1]; }
    byId.set(st.id, new WeakRef(st));
    if (contextRegistry) contextRegistry.register(gl, st);
    slot.alpha = attrs.alpha;
    slot.gl = handle(st);
    return gl;
  }
  const NONE = new Uint8ClampedArray(0); // (pixels: none)
  // What 0864-canvas.js asks of a context.
  function handle(st) {
    return {
      version: st.version,
      // The drawing buffer now, at the canvas's size (toDataURL, toBlob, drawImage, texImage2D of this canvas), or null.
      snapshot() {
        if (st.lost || st.destroyed) return null;
        const px = pixelsOf(st);
        if (!px) return null;
        const r = native(st.id, OP.present, px, 0);
        if (r === null) { lose(st, false); return null; }
        return r ? canvasPixels(st, px) : null;
      },
      // Its canvas was put in the page, with what it drew before (no pixels asked).
      seen() { if (!st.lost && !st.destroyed) native(st.id, OP.present, NONE, 1, 2); },
      // OffscreenCanvas.transferToImageBitmap: the drawing buffer at the canvas's size (or null), then cleared as one
      // presented at a frame's end is, unless preserveDrawingBuffer.
      take() {
        if (st.lost || st.destroyed) return null;
        const px = pixelsOf(st);
        if (!px) return null;
        let r = native(st.id, OP.present, px, 1);
        if (r === false) r = native(st.id, OP.present, px, 0);
        if (r === null || native(st.id, OP.present, px, 2) === null) { lose(st, false); return null; }
        drawn.delete(st);
        st.marked = false;
        shownStates.delete(st);
        return r ? canvasPixels(st, px) : null;
      },
      // The canvas's size set again: the drawing buffer made again (cleared) at it.
      resize() {
        if (st.destroyed) return;
        const [w, h] = sizeOf(st.slot);
        const r = native(st.id, OP.resize, w, h);
        if (Array.isArray(r)) {
          st.w = r[0];
          st.h = r[1];
          dirty(st);
        } else if (!st.lost) {
          // (no buffer of that size could be made: lost natively too, so that a restore makes it again)
          native(st.id, OP.lose);
          lose(st, false);
        }
      },
    };
  }
  // At the end of a call (0864-canvas.js: takeCanvases): each context drawn into gives its pixels to its canvas's slot
  // (px, w, h: what the host shows); at a frame's end, those shown are cleared after (unless preserveDrawingBuffer).
  function flush(frameEnded) {
    for (const st of drawn) {
      st.marked = false;
      const slot = st.slot;
      slot.px = null;
      if (st.lost || st.destroyed) continue;
      if (frameEnded && st.unnamed.size !== 0 && (st.frames = (st.frames + 1) % 120) === 0) letGo(st);
      // (An element's own: the host may be given a texture in place of its pixels, whose room is then never made. An
      // OffscreenCanvas's go to a script.)
      const box = slot.offscreen ? 0 : inPage(slot.element) ? 2 : 1;
      let px = box && !st.px ? markOf(st) : pixelsOf(st);
      if (!px) continue;
      let r = native(st.id, OP.present, px, frameEnded ? 2 : 1, box);
      if (typeof r === 'number') {
        px = pixelsOf(st);
        if (!px) continue;
        r = native(st.id, OP.present, px, frameEnded ? 2 : 1, box);
      }
      if (r === null) { lose(st, false); continue; }
      if (r) {
        slot.px = px;
        slot.w = st.w;
        slot.h = st.h;
        if (!frameEnded) shownStates.add(st);
      }
      shownStates.delete(frameEnded ? st : null);
    }
    drawn.clear();
    if (!frameEnded) return;
    for (const st of shownStates) {
      if (st.lost || st.destroyed) continue;
      // (Not drawn into since: nothing to read, cleared only.)
      const px = st.px ? pixelsOf(st) : markOf(st);
      if (px && native(st.id, OP.present, px, 2, st.px ? 0 : 1) === null) lose(st, false);
    }
    shownStates.clear();
  }
  // Context loss (WebGL 1.0 §5.15.2): lost at once, the page told in a task; restored when it prevented the default
  // (at once after a real loss; by restoreContext() after loseContext() or a loss to make room).
  function lose(st, simulated) {
    if (st.lost || st.destroyed) return;
    st.lost = true;
    st.lostTold = false;
    st.simulated = simulated;
    st.restoreAllowed = false;
    st.errors.length = 0;
    st.objs.clear();
    st.unnamed.clear();
    st.marked = false;
    drawn.delete(st);
    shownStates.delete(st);
    st.slot.px = null;
    queueTask(() => {
      if (st.destroyed) return;
      const e = new WebGLContextEvent('webglcontextlost', { cancelable: true, statusMessage: '' });
      fireEvent(st.canvas, e);
      if (!e.defaultPrevented) return;
      st.restoreAllowed = true;
      if (!simulated) queueTask(() => restore(st));
    });
  }
  function restore(st) {
    if (!st.lost || st.destroyed || !st.restoreAllowed) return;
    if (native(st.id, OP.restore) !== true) return;
    st.lost = false;
    st.lostTold = false;
    st.restoreAllowed = false;
    st.gen++;
    st.errors.length = 0;
    // (the extensions it had stay enabled: their objects are the page's)
    for (const name of st.exts.keys()) native(st.id, OP.enableExtension, name);
    const [w, h] = sizeOf(st.slot);
    const r = native(st.id, OP.resize, w, h);
    if (Array.isArray(r)) { st.w = r[0]; st.h = r[1]; }
    fireEvent(st.canvas, new WebGLContextEvent('webglcontextrestored', { statusMessage: '' }));
    dirty(st);
  }
  function destroy(st) {
    if (st.destroyed) return;
    st.destroyed = true;
    drawn.delete(st);
    shownStates.delete(st);
    byId.delete(st.id);
    native(st.id, OP.destroy);
  }

  return {
    create,
    flush,
    globals: {
      WebGLRenderingContext, WebGL2RenderingContext, WebGLObject, WebGLBuffer, WebGLTexture, WebGLRenderbuffer, WebGLFramebuffer,
      WebGLProgram, WebGLShader, WebGLVertexArrayObject, WebGLSampler, WebGLQuery, WebGLTransformFeedback, WebGLSync,
      WebGLUniformLocation, WebGLActiveInfo, WebGLShaderPrecisionFormat, WebGLContextEvent,
    },
  };
})
