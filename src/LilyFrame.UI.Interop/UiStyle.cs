using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

// Tags of the document ABI (lilyframe_ui.h). Each enumeration lists LilyFrame.Layout's members in
// declaration order, so a value converts between the two by its number. Rust refuses unknown tags.

/// <summary>Outer display type (<c>LF_UI_DISPLAY_*</c>).</summary>
public enum UiDisplay : uint
{
    /// <summary>A flex container.</summary>
    Flex = 0,
    /// <summary>A block container: children stack vertically, as LilyFrame.Layout lays them out.</summary>
    Block = 1,
    /// <summary>Not laid out; the node and its subtree get empty boxes.</summary>
    None = 2,
    /// <summary>A block container that starts a formatting context of its own (<c>flow-root</c>, document ABI 10).</summary>
    FlowRoot = 3,
    /// <summary>
    /// <c>inline</c> (document ABI 13): in a block container, a text leaf's words flow in its lines, and a box's own
    /// inline-level children flow with them; a leaf that is neither is one unbreakable box. A flex item is
    /// <see cref="Block"/>.
    /// </summary>
    Inline = 4,
    /// <summary><c>inline-block</c> (document ABI 13): a <see cref="FlowRoot"/> that is one unbreakable box in a line.</summary>
    InlineBlock = 5,
    /// <summary><c>inline-flex</c> (document ABI 13): a <see cref="Flex"/> container that is one unbreakable box in a line.</summary>
    InlineFlex = 6,
    /// <summary>A table (CSS 2.1 §17, document ABI 15).</summary>
    Table = 7,
    /// <summary>An inline-level table: one unbreakable box in a line.</summary>
    InlineTable = 8,
    /// <summary>A row group (<c>tbody</c>).</summary>
    TableRowGroup = 9,
    /// <summary>A header group (<c>thead</c>): its rows go first.</summary>
    TableHeaderGroup = 10,
    /// <summary>A footer group (<c>tfoot</c>): its rows go last.</summary>
    TableFooterGroup = 11,
    /// <summary>A row (<c>tr</c>).</summary>
    TableRow = 12,
    /// <summary>A cell (<c>td</c>, <c>th</c>): a block container that starts a formatting context.</summary>
    TableCell = 13,
    /// <summary>A caption, above or below its table (<see cref="UiStyle.CaptionSide"/>).</summary>
    TableCaption = 14,
    /// <summary>A column (<c>col</c>).</summary>
    TableColumn = 15,
    /// <summary>A column group (<c>colgroup</c>).</summary>
    TableColumnGroup = 16,
    /// <summary>A grid container (CSS Grid 1, document ABI 16): its tracks from <see cref="UiStyle.SetGridTemplate"/>,
    /// its items placed by their <see cref="UiStyle.GridRowStart"/> and the like.</summary>
    Grid = 17,
    /// <summary>An inline-level grid: one unbreakable box in a line.</summary>
    InlineGrid = 18,
    /// <summary>CSS <c>display: contents</c> (document ABI 22): no box of its own; its children are laid out and painted
    /// in its place, as its parent's. It stays in the tree (events, focus, accessibility) with an empty box.</summary>
    Contents = 19,
    /// <summary><c>display: block math</c> (MathML Core, document ABI 42): laid out by its <see cref="UiMath"/>.</summary>
    Math = 20,
    /// <summary><c>display: inline math</c>: one unbreakable box in a line.</summary>
    InlineMath = 21,
}

/// <summary>
/// CSS <c>cursor</c> (<c>LF_UI_CURSOR_*</c>, document ABI 17): <see cref="Inherit"/> takes the parent's (the root's is
/// <see cref="Auto"/>); then CSS UI 4's keywords, in its order.
/// </summary>
public enum UiCursor : uint
{
    /// <summary>No value of its own: its parent's.</summary>
    Inherit = 0,
    /// <summary><c>auto</c>.</summary>
    Auto = 1,
    /// <summary><c>default</c>.</summary>
    Default = 2,
    /// <summary><c>none</c>.</summary>
    None = 3,
    /// <summary><c>context-menu</c>.</summary>
    ContextMenu = 4,
    /// <summary><c>help</c>.</summary>
    Help = 5,
    /// <summary><c>pointer</c>.</summary>
    Pointer = 6,
    /// <summary><c>progress</c>.</summary>
    Progress = 7,
    /// <summary><c>wait</c>.</summary>
    Wait = 8,
    /// <summary><c>cell</c>.</summary>
    Cell = 9,
    /// <summary><c>crosshair</c>.</summary>
    Crosshair = 10,
    /// <summary><c>text</c>.</summary>
    Text = 11,
    /// <summary><c>vertical-text</c>.</summary>
    VerticalText = 12,
    /// <summary><c>alias</c>.</summary>
    Alias = 13,
    /// <summary><c>copy</c>.</summary>
    Copy = 14,
    /// <summary><c>move</c>.</summary>
    Move = 15,
    /// <summary><c>no-drop</c>.</summary>
    NoDrop = 16,
    /// <summary><c>not-allowed</c>.</summary>
    NotAllowed = 17,
    /// <summary><c>grab</c>.</summary>
    Grab = 18,
    /// <summary><c>grabbing</c>.</summary>
    Grabbing = 19,
    /// <summary><c>all-scroll</c>.</summary>
    AllScroll = 20,
    /// <summary><c>col-resize</c>.</summary>
    ColResize = 21,
    /// <summary><c>row-resize</c>.</summary>
    RowResize = 22,
    /// <summary><c>nresize</c>.</summary>
    NResize = 23,
    /// <summary><c>eresize</c>.</summary>
    EResize = 24,
    /// <summary><c>sresize</c>.</summary>
    SResize = 25,
    /// <summary><c>wresize</c>.</summary>
    WResize = 26,
    /// <summary><c>ne-resize</c>.</summary>
    NeResize = 27,
    /// <summary><c>nw-resize</c>.</summary>
    NwResize = 28,
    /// <summary><c>se-resize</c>.</summary>
    SeResize = 29,
    /// <summary><c>sw-resize</c>.</summary>
    SwResize = 30,
    /// <summary><c>ew-resize</c>.</summary>
    EwResize = 31,
    /// <summary><c>ns-resize</c>.</summary>
    NsResize = 32,
    /// <summary><c>nesw-resize</c>.</summary>
    NeswResize = 33,
    /// <summary><c>nwse-resize</c>.</summary>
    NwseResize = 34,
    /// <summary><c>zoom-in</c>.</summary>
    ZoomIn = 35,
    /// <summary><c>zoom-out</c>.</summary>
    ZoomOut = 36,
}

/// <summary>CSS <c>user-select</c> (<c>LF_UI_USER_SELECT_*</c>, document ABI 17).</summary>
public enum UiUserSelect : uint
{
    /// <summary>As CSS UI 4 resolves it: contain on editable content, else the parent's none or all, else text.</summary>
    Auto = 0,
    /// <summary>Not selectable.</summary>
    None = 1,
    /// <summary>Selectable text.</summary>
    Text = 2,
    /// <summary>Selected as a whole.</summary>
    All = 3,
    /// <summary>A selection starting inside stays inside.</summary>
    Contain = 4,
}

/// <summary>How a node takes the pointer (<c>LF_UI_POINTER_*</c>, document ABI 17).</summary>
[Flags]
public enum UiPointerFlags : uint
{
    /// <summary>Nothing special.</summary>
    None = 0,
    /// <summary>Editable content (a text field, <c>contenteditable</c>), with its subtree: its <c>auto</c> cursor is
    /// <c>text</c>.</summary>
    Editable = 1,
    /// <summary><c>pointer-events: none</c>: never hit (its children still can be).</summary>
    PointerEventsNone = 2,
}

/// <summary>CSS <c>margin-trim</c> (<c>LF_UI_MARGIN_TRIM_*</c>, document ABI 20), patched with
/// <see cref="UiStyleFields.Margin"/>. A block container trims its first in-flow children's block-start margins and
/// its last ones' block-end margins, with every margin collapsing with them; the inline bits do nothing yet.</summary>
[Flags]
public enum UiMarginTrim : uint
{
    /// <summary><c>none</c>.</summary>
    None = 0,
    /// <summary><c>block-start</c>.</summary>
    BlockStart = 1,
    /// <summary><c>inline-end</c>.</summary>
    InlineEnd = 2,
    /// <summary><c>block-end</c>.</summary>
    BlockEnd = 4,
    /// <summary><c>inline-start</c>.</summary>
    InlineStart = 8,
    /// <summary><c>block</c>: both block edges.</summary>
    Block = BlockStart | BlockEnd,
    /// <summary><c>inline</c>: both inline edges.</summary>
    Inline = InlineStart | InlineEnd,
}

/// <summary>
/// The cursor at a point (<c>lf_ui_cursor</c>, 24 bytes, document ABI 17): the node hit (<see cref="UiNodeId.None"/>
/// for none), its cursor with <c>auto</c> resolved, and the host's image for it (0 for none).
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiCursorHit(UiNodeId Node, UiCursor Cursor, uint Image);

/// <summary>
/// A node's scroll position (<c>lf_ui_scroll</c>, 64 bytes, document ABI 18): where to scroll it (its limits
/// ignored), or where it is scrolled and how far it scrolls: its scrollable overflow past its
/// scrollport, right and down (<see cref="MaxX"/>, <see cref="MaxY"/>), or left and up, negative, where its content goes
/// that way (<see cref="MinX"/>, <see cref="MinY"/>, document ABI 52); 0 for a box that is not a scroll container.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiScroll(UiNodeId Node, double X, double Y, double MaxX = 0, double MaxY = 0, double MinX = 0, double MinY = 0);

/// <summary>What <see cref="UiBox"/> says of a node's box (<c>LF_UI_BOX_*</c>, document ABI 26).</summary>
[Flags]
public enum UiBoxFlags : uint
{
    /// <summary>No box (<c>display: none</c> on it or an ancestor, <c>display: contents</c>), or no live node.</summary>
    None = 0,
    /// <summary>It has a box.</summary>
    LaidOut = 1,
    /// <summary>A scroll container (<c>overflow</c> hidden, scroll or auto).</summary>
    Scrolls = 2,
    /// <summary>A fixed box or inside one: no scroll offset moves it.</summary>
    Fixed = 4,
    /// <summary>An inline box: its client sizes are zero.</summary>
    Inline = 8,
}

/// <summary>A node's boxes as the CSSOM View reads them (<c>lf_ui_box</c>, document ABI 26; the drawn box, 46), in
/// scene coordinates.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiBox
{
    /// <summary>The node, <see cref="UiNodeId.None"/> for one that is not live.</summary>
    public readonly UiNodeId Node;
    /// <summary>What the box is.</summary>
    public readonly UiBoxFlags Flags;
    private readonly uint _reserved;
    /// <summary>The border box as laid out, moved by its scroll containers' offsets: its size untransformed
    /// (<c>offsetWidth</c>, <c>ResizeObserver</c>); <see cref="DrawnX"/> is where it is drawn.</summary>
    public readonly double X;
    /// <summary>See <see cref="X"/>.</summary>
    public readonly double Y;
    /// <summary>See <see cref="X"/>.</summary>
    public readonly double Width;
    /// <summary>See <see cref="X"/>.</summary>
    public readonly double Height;
    /// <summary>Used margins, physical (auto ones as distributed).</summary>
    public readonly UiEdges Margin;
    /// <summary>Border widths (<c>clientLeft</c>, <c>clientTop</c>).</summary>
    public readonly UiEdges Border;
    /// <summary>Used padding.</summary>
    public readonly UiEdges Padding;
    /// <summary>The padding box less the scrollbars (<c>clientWidth</c>); 0 for an inline box.</summary>
    public readonly double ClientWidth;
    /// <summary>See <see cref="ClientWidth"/>.</summary>
    public readonly double ClientHeight;
    /// <summary>The client size plus how far it scrolls (<c>scrollWidth</c>).</summary>
    public readonly double ScrollWidth;
    /// <summary>See <see cref="ScrollWidth"/>.</summary>
    public readonly double ScrollHeight;
    /// <summary>Where it is scrolled (<c>scrollLeft</c>).</summary>
    public readonly double ScrollX;
    /// <summary>See <see cref="ScrollX"/>.</summary>
    public readonly double ScrollY;
    /// <summary>Its nearest positioned ancestor, else (when it is not positioned) its nearest table cell or table, else
    /// the root; <see cref="UiNodeId.None"/> for the root and a fixed box.</summary>
    public readonly UiNodeId OffsetParent;
    /// <summary>Its border box from the offset parent's padding edge, as laid out (<c>offsetLeft</c>).</summary>
    public readonly double OffsetX;
    /// <summary>See <see cref="OffsetX"/>.</summary>
    public readonly double OffsetY;
    /// <summary>The border box where it is drawn (document ABI 46; <c>getBoundingClientRect</c>,
    /// <c>IntersectionObserver</c>): through its own and its ancestors' transformations, the scroll offsets between
    /// them, the bounds of its corners; <see cref="X"/>.. when nothing transforms it; its edges within ±1e18, so its
    /// width and height at most 2e18.</summary>
    public readonly double DrawnX;
    /// <summary>See <see cref="DrawnX"/>.</summary>
    public readonly double DrawnY;
    /// <summary>See <see cref="DrawnX"/>.</summary>
    public readonly double DrawnWidth;
    /// <summary>See <see cref="DrawnX"/>.</summary>
    public readonly double DrawnHeight;
}

/// <summary>A grid container's CSS <c>grid-auto-flow</c> (<c>LF_UI_GRID_FLOW_*</c>, document ABI 16).</summary>
[Flags]
public enum UiGridFlow : uint
{
    /// <summary>Auto-placed items fill rows.</summary>
    Row = 0,
    /// <summary>Auto-placed items fill columns.</summary>
    Column = 1,
    /// <summary>Or-ed: auto-placement fills the holes it left.</summary>
    Dense = 2,
}

/// <summary>What one end of a grid item's placement is (<c>LF_UI_GRID_LINE_*</c>, document ABI 16).</summary>
public enum UiGridLineKind : uint
{
    /// <summary>Placed automatically.</summary>
    Auto = 0,
    /// <summary>A line: its number (negative from the end), or with a name the number-th line so named.</summary>
    Line = 1,
    /// <summary>A span of tracks, or with a name up to the number-th line so named.</summary>
    Span = 2,
}

/// <summary>
/// One end of a grid item's placement (<c>lf_ui_grid_line</c>, 16 bytes, document ABI 16): CSS's
/// <c>grid-row-start</c> and the like. Build it with <see cref="Line"/>, <see cref="Span"/>, <see cref="NamedLine"/>
/// or <see cref="NamedSpan"/>; the default is <c>auto</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public record struct UiGridLine
{
    /// <summary>What it is.</summary>
    public UiGridLineKind Kind;
    /// <summary>The line's number (from 1; negative from the end; not 0), the span's count (at least 1), or with a name
    /// the count of lines so named (0: the name alone, or a span of 1). Any value: the layout clamps the lines it
    /// resolves to within 10,000,000 of the explicit grid's first line, as Chromium (document ABI 17).</summary>
    public int Integer;
    /// <summary>The name's first byte in the batch's text; 0 without a name.</summary>
    public uint NameOffset;
    /// <summary>The name's length; 0 without one.</summary>
    public uint NameLength;

    /// <summary>The <paramref name="number"/>-th line (negative from the end).</summary>
    public static UiGridLine Line(int number) => new() { Kind = UiGridLineKind.Line, Integer = number };

    /// <summary>A span of <paramref name="count"/> tracks.</summary>
    public static UiGridLine Span(int count) => new() { Kind = UiGridLineKind.Span, Integer = count };

    /// <summary>The <paramref name="number"/>-th line named <paramref name="name"/> (a range of the batch's text);
    /// 0 is the name alone.</summary>
    public static UiGridLine NamedLine(UiTextRange name, int number = 0) => new()
    {
        Kind = UiGridLineKind.Line,
        Integer = number,
        NameOffset = name.Length == 0 ? 0 : name.Offset,
        NameLength = name.Length,
    };

    /// <summary>A span up to the <paramref name="count"/>-th line named <paramref name="name"/>.</summary>
    public static UiGridLine NamedSpan(UiTextRange name, int count = 1) => new()
    {
        Kind = UiGridLineKind.Span,
        Integer = count,
        NameOffset = name.Length == 0 ? 0 : name.Offset,
        NameLength = name.Length,
    };
}

/// <summary>A table's CSS <c>table-layout</c> (<c>LF_UI_TABLE_LAYOUT_*</c>, document ABI 15).</summary>
public enum UiTableLayout : uint
{
    /// <summary>Columns sized by their cells' content.</summary>
    Auto = 0,
    /// <summary>Columns sized by the first row and the table's width.</summary>
    Fixed = 1,
    /// <summary>
    /// Or-ed in (document ABI 48, <c>LF_UI_TABLE_TRACK_COLLAPSED</c>): a table row, row group, column or column group
    /// whose computed <c>visibility</c> is <c>collapse</c> (refused on any other display).
    /// </summary>
    TrackCollapsed = 0x100,
}

/// <summary>A table's CSS <c>border-collapse</c> (<c>LF_UI_BORDER_*</c>, document ABI 15).</summary>
public enum UiBorderCollapse : uint
{
    /// <summary>Each cell has its own borders, <see cref="UiStyle.BorderSpacingX"/> and Y apart.</summary>
    Separate = 0,
    /// <summary>Adjacent borders are one.</summary>
    Collapse = 1,
}

/// <summary>A caption's CSS <c>caption-side</c> (<c>LF_UI_CAPTION_*</c>, document ABI 15).</summary>
public enum UiCaptionSide : uint
{
    /// <summary>Above the table.</summary>
    Top = 0,
    /// <summary>Below it.</summary>
    Bottom = 1,
}

/// <summary>
/// <c>justify-self</c> / <c>justify-items</c> of a block-level box in block layout (<c>LF_UI_JUSTIFY_SELF_*</c>, document
/// ABI 10); or <see cref="Safe"/> into a value to fall back to the start when the box is wider than its line.
/// </summary>
public enum UiJustify : uint
{
    /// <summary>justify-self: the parent's justify-items; justify-items: normal.</summary>
    Auto = 0,
    /// <summary>Fill the line.</summary>
    Normal = 1,
    Stretch = 2,
    /// <summary>Start, end and center give an auto width its content's width.</summary>
    Start = 3,
    End = 4,
    Center = 5,
    /// <summary>
    /// <c>baseline</c> and <c>last baseline</c> (document ABI 36): in a grid, the items of a column share their left border
    /// edges, the group at the column's start or end; in block layout, as <see cref="Start"/>.
    /// </summary>
    Baseline = 6,
    LastBaseline = 7,
    /// <summary>Or-ed into a value: safe overflow alignment.</summary>
    Safe = 0x100,
}

/// <summary>Main axis of a flex container (<c>LF_UI_DIRECTION_*</c>).</summary>
public enum UiFlexDirection : uint
{
    /// <summary>Left to right.</summary>
    Row = 0,
    /// <summary>Right to left.</summary>
    RowReverse = 1,
    /// <summary>Top to bottom.</summary>
    Column = 2,
    /// <summary>Bottom to top.</summary>
    ColumnReverse = 3,
}

/// <summary>Line breaking of a flex container (<c>LF_UI_WRAP_*</c>).</summary>
public enum UiFlexWrap : uint
{
    /// <summary>One line.</summary>
    NoWrap = 0,
    /// <summary>Lines stack in the cross direction.</summary>
    Wrap = 1,
    /// <summary>Lines stack against the cross direction.</summary>
    WrapReverse = 2,
    /// <summary>
    /// CSS <c>flex-wrap: balance</c> (document ABI 33): as many lines as <see cref="Wrap"/> makes, the items shared among
    /// them so that what each line leaves is as even as it can be.
    /// </summary>
    Balance = 3,
    /// <summary>CSS <c>flex-wrap: wrap-reverse balance</c> (document ABI 52): those lines stacked against the cross direction.</summary>
    BalanceReverse = 4,
}

/// <summary>Main-axis distribution of free space (<c>LF_UI_JUSTIFY_*</c>).</summary>
public enum UiJustifyContent : uint
{
    /// <summary>Packed at the start.</summary>
    FlexStart = 0,
    /// <summary>Packed at the end.</summary>
    FlexEnd = 1,
    /// <summary>Centered.</summary>
    Center = 2,
    /// <summary>Space between items only.</summary>
    SpaceBetween = 3,
    /// <summary>Half spaces at the edges.</summary>
    SpaceAround = 4,
    /// <summary>Equal spaces, edges included.</summary>
    SpaceEvenly = 5,
    /// <summary>A grid's auto tracks share the free room: its <c>normal</c> (document ABI 16); in a flex container, as
    /// <see cref="FlexStart"/>.</summary>
    Stretch = 6,
    /// <summary>CSS <c>baseline</c> content alignment (document ABI 48, <c>LF_UI_JUSTIFY_BASELINE</c>). Edge 158 refuses
    /// it on <c>justify-content</c>: no compiler writes it.</summary>
    Baseline = 7,
    /// <summary>CSS <c>last baseline</c> (document ABI 48, <c>LF_UI_JUSTIFY_LAST_BASELINE</c>); not written either.</summary>
    LastBaseline = 8,
    /// <summary>CSS <c>safe</c> (document ABI 48, <c>LF_UI_ALIGN_SAFE</c>), or-ed into the value: a content that
    /// overflows its container is aligned to the start.</summary>
    Safe = 0x100,
}

/// <summary>Cross-axis alignment of items (<c>LF_UI_ALIGN_*</c>).</summary>
public enum UiAlign : uint
{
    /// <summary>The parent's <see cref="UiStyle.AlignItems"/>; valid for <see cref="UiStyle.AlignSelf"/> only.</summary>
    Auto = 0,
    /// <summary>Cross start.</summary>
    FlexStart = 1,
    /// <summary>Cross end.</summary>
    FlexEnd = 2,
    /// <summary>Centered.</summary>
    Center = 3,
    /// <summary>Stretched to the line when the cross size is auto.</summary>
    Stretch = 4,
    /// <summary>Laid out as <see cref="FlexEnd"/>: there is no text baseline yet.</summary>
    Baseline = 5,
    /// <summary>CSS <c>normal</c> (document ABI 24): <see cref="Stretch"/> in a flex line; in a grid area, stretched for
    /// a box without a ratio, else at the start.</summary>
    Normal = 6,
    /// <summary>CSS <c>last baseline</c> (document ABI 28): on the line's or row's shared last baseline, the group at
    /// the end; in a flex column, at the end.</summary>
    LastBaseline = 7,
    /// <summary>CSS <c>safe</c> (document ABI 48, <c>LF_UI_ALIGN_SAFE</c>), or-ed into <see cref="UiStyle.AlignItems"/>
    /// or <see cref="UiStyle.AlignSelf"/>: a box that overflows its area is aligned to the start.</summary>
    Safe = 0x100,
}

/// <summary>Cross-axis distribution of flex lines (<c>LF_UI_ALIGN_CONTENT_*</c>).</summary>
public enum UiAlignContent : uint
{
    /// <summary>Packed at the start.</summary>
    FlexStart = 0,
    /// <summary>Packed at the end.</summary>
    FlexEnd = 1,
    /// <summary>Centered.</summary>
    Center = 2,
    /// <summary>Lines grow to fill the container.</summary>
    Stretch = 3,
    /// <summary>Space between lines only.</summary>
    SpaceBetween = 4,
    /// <summary>Half spaces at the edges.</summary>
    SpaceAround = 5,
    /// <summary>Equal spaces, edges included.</summary>
    SpaceEvenly = 6,
    /// <summary>CSS <c>baseline</c> and <c>first baseline</c> (document ABI 48, <c>LF_UI_ALIGN_CONTENT_BASELINE</c>).</summary>
    Baseline = 7,
    /// <summary>CSS <c>last baseline</c> (document ABI 48, <c>LF_UI_ALIGN_CONTENT_LAST_BASELINE</c>). Edge 158 refuses it
    /// on <c>align-content</c> (only <c>first</c> is taken there): no compiler writes it.</summary>
    LastBaseline = 8,
    /// <summary>CSS <c>safe</c> (document ABI 48, <c>LF_UI_ALIGN_SAFE</c>), or-ed into the value.</summary>
    Safe = 0x100,

    /// <summary>CSS <c>unsafe</c> on a block container (document ABI 52, <c>LF_UI_ALIGN_UNSAFE</c>), or-ed into the value:
    /// a content higher than it goes over its start.</summary>
    Unsafe = 0x200,
}

/// <summary>CSS <c>float</c> (<c>LF_UI_FLOAT_*</c>, document ABI 21), patched with <see cref="UiStyleFields.Position"/>:
/// a child of a block container out of the flow at its left or right; a flex or grid item's does nothing.</summary>
public enum UiFloat : uint
{
    /// <summary><c>none</c>.</summary>
    None = 0,
    /// <summary><c>left</c> (the host maps <c>inline-start</c> by the direction).</summary>
    Left = 1,
    /// <summary><c>right</c>.</summary>
    Right = 2,
}

/// <summary>CSS <c>contain</c>'s size containment (<c>LF_UI_CONTAIN_*</c>, document ABI 29): a box contained in an axis
/// sizes as if it had no content there (its <c>contain-intrinsic-size</c>, else nothing), then lays its children out in
/// it.</summary>
[Flags]
public enum UiContain : uint
{
    /// <summary>No size containment.</summary>
    None = 0,
    /// <summary><c>contain: inline-size</c>.</summary>
    InlineSize = 1,
    /// <summary>The block axis (with <see cref="InlineSize"/>, <c>contain: size</c>).</summary>
    BlockSize = 2,
    /// <summary><c>contain: size</c> (and <c>strict</c>).</summary>
    Size = 3,
    /// <summary>No CSS value (<c>LF_UI_CONTAIN_FIRST_LINE</c>, document ABI 52): with <c>display: none</c>, a node its
    /// block's first line takes in place of the one before it (<c>::first-line</c>).</summary>
    FirstLine = 64,
    /// <summary>No CSS value (<c>LF_UI_CONTAIN_SPACED</c>, document ABI 52): an atomic inline that is a list item's marker,
    /// after which white space collapses as at the line's start.</summary>
    Spaced = 128,
    /// <summary>No CSS value (<c>LF_UI_CONTAIN_COMPRESSIBLE</c>, document ABI 49): a form control whose inline size does
    /// not come from its content (Blink's text fields, text areas and menu lists). With a percentage in its width, its
    /// min-content width is nothing and its min-content contribution its border and padding (CSS Sizing 3 §5.2.2);
    /// its max-content sizes and a percentage maximum width are unchanged. A compiler gives such a control
    /// <see cref="InlineSize"/> and its intrinsic width as <c>contain-intrinsic-width</c> too.</summary>
    Compressible = 256,
}

/// <summary>CSS <c>direction</c> (<c>LF_UI_TEXT_DIRECTION_*</c>, document ABI 27), patched with <see cref="UiStyleFields.Display"/>:
/// the host sends every node's computed value (it is inherited, and body's goes to html).</summary>
public enum UiTextDirection : uint
{
    /// <summary><c>ltr</c>.</summary>
    Ltr = 0,
    /// <summary><c>rtl</c>: lines run from the right (from the bottom in a vertical writing mode).</summary>
    Rtl = 1,
}

/// <summary>CSS <c>writing-mode</c> (<c>LF_UI_WRITING_MODE_*</c>, document ABI 25), patched with
/// <see cref="UiStyleFields.Display"/>: the host sends every node's computed value (it is inherited) and makes an inline
/// box whose writing mode is not its parent's an inline-block (CSS Writing Modes 3 §3.1).</summary>
public enum UiWritingMode : uint
{
    /// <summary><c>horizontal-tb</c>.</summary>
    HorizontalTb = 0,
    /// <summary><c>vertical-rl</c>: lines run down and stack from the right.</summary>
    VerticalRl = 1,
    /// <summary><c>vertical-lr</c>: lines run down and stack from the left.</summary>
    VerticalLr = 2,
    /// <summary><c>sideways-rl</c>: laid out as <c>vertical-rl</c>.</summary>
    SidewaysRl = 3,
    /// <summary><c>sideways-lr</c>: lines run up and stack from the left.</summary>
    SidewaysLr = 4,
}

/// <summary>CSS <c>clear</c> (<c>LF_UI_CLEAR_*</c>, document ABI 21), patched with <see cref="UiStyleFields.Position"/>.</summary>
public enum UiClear : uint
{
    /// <summary><c>none</c>.</summary>
    None = 0,
    /// <summary>Below the left floats.</summary>
    Left = 1,
    /// <summary>Below the right floats.</summary>
    Right = 2,
    /// <summary>Below every float.</summary>
    Both = 3,
}

/// <summary>Positioning scheme (<c>LF_UI_POSITION_*</c>).</summary>
public enum UiPosition : uint
{
    /// <summary>In flow, offset by its insets; the containing block of its absolute descendants.</summary>
    Relative = 0,
    /// <summary>
    /// Out of flow, placed by its insets in its containing block's padding box: the nearest ancestor that is not
    /// static, or the root.
    /// </summary>
    Absolute = 1,
    /// <summary>In flow, insets ignored; not a containing block (document ABI 8).</summary>
    Static = 2,
    /// <summary>
    /// CSS <c>position: fixed</c> (document ABI 19), the root as the viewport: out of flow in the root's padding box,
    /// a stacking context, moved by no scroll offset and clipped by no ancestor but the root.
    /// </summary>
    Fixed = 3,
    /// <summary>
    /// CSS <c>position: sticky</c> (document ABI 30): in flow and a containing block, its insets keeping it inside its
    /// scrollport (less its scroll container's padding) within its containing block; scroll offsets do not move it yet.
    /// </summary>
    Sticky = 4,
}

/// <summary>
/// Overflow behaviour (<c>LF_UI_OVERFLOW_*</c>). Layout uses it only for automatic minimum sizes (hidden, scroll
/// and auto have none); nothing is clipped or scrolled yet.
/// </summary>
public enum UiOverflow : uint
{
    /// <summary>Visible.</summary>
    Visible = 0,
    /// <summary>Hidden.</summary>
    Hidden = 1,
    /// <summary>Scroll.</summary>
    Scroll = 2,
    /// <summary>Auto.</summary>
    Auto = 3,
    /// <summary>Clip.</summary>
    Clip = 4,
}

/// <summary>Box that sizes, basis and aspect ratio apply to (<c>LF_UI_BOX_SIZING_*</c>).</summary>
public enum UiBoxSizing : uint
{
    /// <summary>The content box.</summary>
    ContentBox = 0,
    /// <summary>The border box.</summary>
    BorderBox = 1,
}

/// <summary>How a node is sized (<c>LF_UI_CONTENT_*</c>).</summary>
public enum UiContentKind : uint
{
    /// <summary>By its style, as a box.</summary>
    None = 0,
    /// <summary>A leaf (text, an image) whose content box <see cref="IUiMeasurer"/> sizes; it has no children.</summary>
    Measured = 1,
    /// <summary>
    /// A replaced element (document ABI 35: an image, a canvas, an iframe, an inline svg): measured as <see cref="Measured"/>,
    /// sized as CSS sizes replaced boxes (its natural width, not its line; normal alignment does not stretch it in a grid).
    /// </summary>
    Replaced = 4,
    /// <summary>
    /// A text leaf the document sets and measures itself (document ABI 4): <see cref="UiStyle.Font"/>, the string's
    /// range in the batch's text and the text style; it has no children.
    /// </summary>
    Text = 2,
    /// <summary>
    /// A forced line break (<c>&lt;br&gt;</c>, document ABI 13): an inline leaf with no content or text range; its font
    /// (<see cref="UiStyle.SetStrut"/>), when set, is on its line, and its box is at the end of its line's text.
    /// </summary>
    Break = 3,
}

/// <summary>
/// A text leaf's CSS <c>white-space</c> (<c>LF_UI_WHITE_SPACE_*</c>; <see cref="Normal"/> and <see cref="NoWrap"/>
/// since document ABI 11, the others since 14). Where newlines are kept, each (<c>\n</c>, <c>\r\n</c>, <c>\r</c>) is a
/// forced break, a newline at the very end starts no line, and an empty text is one empty line (a text field's); a tab
/// is one space's advance for now.
/// </summary>
public enum UiWhiteSpace : uint
{
    /// <summary>Spaces, tabs and newlines collapse into one space; lines break at spaces.</summary>
    Normal = 0,
    /// <summary>Collapsed as <see cref="Normal"/>; one line: no break.</summary>
    NoWrap = 1,
    /// <summary>Spaces and tabs kept, newlines break lines; no other break (<c>&lt;pre&gt;</c>, a one-line field).</summary>
    Pre = 2,
    /// <summary>Kept as <see cref="Pre"/>, lines wrap after spaces, and spaces at a line's end hang (a text area).</summary>
    PreWrap = 3,
    /// <summary>Spaces and tabs collapse, newlines break lines, lines wrap.</summary>
    PreLine = 4,
    /// <summary>Kept as <see cref="PreWrap"/>, but spaces at a line's end take room.</summary>
    BreakSpaces = 5,
}

/// <summary>
/// A text's CSS <c>font-kerning</c> (<c>LF_UI_FONT_KERNING_*</c>, document ABI 39): whether the font's kerning pairs
/// apply, within its words and with the next text.
/// </summary>
public enum UiFontKerning : uint
{
    /// <summary>The initial value: the pairs apply (as Edge 158 kerns).</summary>
    Auto = 0,
    /// <summary>The pairs apply.</summary>
    Normal = 1,
    /// <summary>No pairs.</summary>
    None = 2,
}

/// <summary>
/// Where an inline-level box finds its baseline in its line (<c>LF_UI_BASELINE_*</c>, document ABI 45): Blink's
/// <c>ShouldIgnoreOverflowPropertyForInlineBlockBaseline</c> and <c>InlineBlockBaselineEdge</c>.
/// <see cref="IgnoresOverflow"/> or-ed with one edge, zero for every box but the form controls, and with the line of
/// <c>baseline-source</c>.
/// </summary>
[Flags]
public enum UiBaselineFlags : uint
{
    /// <summary>The margin edge (CSS 2.1's inline-block whose overflow is not visible), and overflow taken into account.</summary>
    None = 0,
    /// <summary>Its own baseline (its last line box's) whatever its overflow.</summary>
    IgnoresOverflow = 1,
    /// <summary>With no line box: the margin edge (zero).</summary>
    EdgeMargin = 0,
    /// <summary>With no line box: the border edge (a checkbox, a radio, a range input).</summary>
    EdgeBorder = 2,
    /// <summary>With no line box: the content edge (a button).</summary>
    EdgeContent = 4,
    /// <summary>Document ABI 52: <c>baseline-source: first</c>.</summary>
    SourceFirst = 8,
    /// <summary><c>baseline-source: last</c> (a button's).</summary>
    SourceLast = 16,
}

/// <summary>
/// CSS <c>overflow-wrap</c> (bits 0 and 1) and <c>word-break</c> (bits 2 and 3) of a text, and an inline box's
/// <c>unicode-bidi</c> (bits 4 to 6), document ABI 41 (<c>LF_UI_TEXT_FLAGS_*</c>): one value of each, or-ed; zero is
/// <c>normal</c> for all three.
/// </summary>
[Flags]
public enum UiTextFlags : uint
{
    /// <summary>Both <c>normal</c>.</summary>
    None = 0,
    /// <summary><c>overflow-wrap: break-word</c>: a word that does not fit a line of its own breaks where it overflows.</summary>
    OverflowWrapBreakWord = 1,
    /// <summary><c>overflow-wrap: anywhere</c>: the same, and min-content sizes break it anywhere too.</summary>
    OverflowWrapAnywhere = 2,
    /// <summary><c>word-break: break-all</c>: lines break between any two letters.</summary>
    WordBreakBreakAll = 1 << 2,
    /// <summary><c>word-break: keep-all</c>.</summary>
    WordBreakKeepAll = 2 << 2,
    /// <summary><c>word-break: break-word</c>: <c>normal</c> with <c>overflow-wrap: anywhere</c>.</summary>
    WordBreakBreakWord = 3 << 2,
    /// <summary>
    /// An inline box's <c>unicode-bidi: embed</c> (bits 4 to 6, sent with its strut): in its direction, what RLE or LRE
    /// opens for the bidi algorithm, from its start edge to its end edge.
    /// </summary>
    UnicodeBidiEmbed = 1 << 4,
    /// <summary><c>unicode-bidi: isolate</c>: what RLI or LRI opens.</summary>
    UnicodeBidiIsolate = 2 << 4,
    /// <summary><c>unicode-bidi: bidi-override</c>: what RLO or LRO opens.</summary>
    UnicodeBidiBidiOverride = 3 << 4,
    /// <summary><c>unicode-bidi: isolate-override</c>: an isolate holding an override.</summary>
    UnicodeBidiIsolateOverride = 4 << 4,
    /// <summary><c>unicode-bidi: plaintext</c>: an isolate on an inline box; on a block container each paragraph has the direction of its first strong character.</summary>
    UnicodeBidiPlaintext = 5 << 4,
    /// <summary><c>unicode-bidi: plaintext</c> on a block container whose <c>text-align</c> is <c>left</c> or <c>right</c>: its lines stay on that side.</summary>
    UnicodeBidiPlaintextAligned = 6 << 4,
    /// <summary><c>text-wrap-style: balance</c> on a block container: lines as even as their count allows.</summary>
    WrapBalance = 1 << 19,
    /// <summary><c>text-wrap-style: pretty</c> on a block container: no lone short word on the last line.</summary>
    WrapPretty = 2 << 19,
}

/// <summary>
/// A text leaf's CSS <c>text-align</c> (<c>LF_UI_TEXT_ALIGN_*</c>, document ABI 11), left to right: where each line goes
/// in the content box. Paint only: patching it alone lays nothing out again. A line wider than the box is at the start.
/// </summary>
public enum UiTextAlign : uint
{
    /// <summary>At the start (left).</summary>
    Start = 0,
    /// <summary>At the end (right).</summary>
    End = 1,
    /// <summary>Centered.</summary>
    Center = 2,
    /// <summary>Every line but the last fills the width, the room shared by the spaces between its words.</summary>
    Justify = 3,
}

/// <summary>
/// A box's transformation (<c>lf_ui_style.transform</c>, document ABI 37): the map of the points of its border box,
/// relative to its top left corner, <c>x' = A x + C y + E + Ew w + Eh h</c>, <c>y' = B x + D y + F + Fw w + Fh h</c> for a
/// border box <c>w</c> by <c>h</c> (percentages of <c>translate</c> and <c>transform-origin</c> are of it). All zero (the
/// default) is none; <see cref="Identity"/> is a transformation (document ABI 43: <c>transform: scale(1)</c> makes a
/// stacking context and contains absolute and fixed boxes). The core draws and hit-tests a box through it when it only moves and
/// scales along the axes (<see cref="AxisAligned"/>); others are drawn as none for now.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct UiTransform : IEquatable<UiTransform>
{
    public double A, B, C, D, E, F, Ew, Fw, Eh, Fh;

    public UiTransform(double a, double b, double c, double d, double e, double f, double ew, double fw, double eh, double fh) =>
        (A, B, C, D, E, F, Ew, Fw, Eh, Fh) = (a, b, c, d, e, f, ew, fw, eh, fh);

    public static UiTransform Identity => new(1, 0, 0, 1, 0, 0, 0, 0, 0, 0);

    /// <summary>None: the default (all zero). The identity is a transformation (document ABI 43).</summary>
    public readonly bool IsNone => Equals(default);

    /// <summary>It only moves and scales along the axes, without flipping: what the core draws transformed.</summary>
    public readonly bool AxisAligned => B == 0 && C == 0 && A > 0 && D > 0;

    public readonly bool Equals(UiTransform other) =>
        A.Equals(other.A) && B.Equals(other.B) && C.Equals(other.C) && D.Equals(other.D) && E.Equals(other.E) &&
        F.Equals(other.F) && Ew.Equals(other.Ew) && Fw.Equals(other.Fw) && Eh.Equals(other.Eh) && Fh.Equals(other.Fh);

    public override readonly bool Equals(object? obj) => obj is UiTransform other && Equals(other);

    public override readonly int GetHashCode() => HashCode.Combine(HashCode.Combine(A, B, C, D, E), HashCode.Combine(F, Ew, Fw, Eh, Fh));

    public override readonly string ToString() => FormattableString.Invariant($"({A} {B} {C} {D} {E} {F}; w {Ew} {Fw}; h {Eh} {Fh})");

    public static bool operator ==(UiTransform left, UiTransform right) => left.Equals(right);

    public static bool operator !=(UiTransform left, UiTransform right) => !left.Equals(right);
}

/// <summary>Whether <see cref="UiStyle.ZIndex"/> is <c>auto</c> or an integer (<c>LF_UI_Z_INDEX_*</c>, document ABI 12).</summary>
public enum UiZIndexKind : uint
{
    /// <summary><c>auto</c>: no stacking context of its own; <see cref="UiStyle.ZIndex"/> is 0.</summary>
    Auto = 0,
    /// <summary>An integer: a positioned box, or a flex item, is a stacking context in that layer of its parent's.</summary>
    Integer = 1,
}

/// <summary>
/// CSS <c>vertical-align</c> of an inline-level box (<c>LF_UI_VERTICAL_ALIGN_*</c>, document ABI 14): where it sits in
/// its line, from its parent's baseline (the inline box it is in, or its block container); an inline box moves what it
/// holds with it.
/// </summary>
public enum UiVerticalAlign : uint
{
    /// <summary>On the parent's baseline.</summary>
    Baseline = 0,
    /// <summary>Lowered by a fifth of the parent's font size and a pixel.</summary>
    Sub = 1,
    /// <summary>Raised by a third of the parent's font size and a pixel.</summary>
    Super = 2,
    /// <summary>Its top at the top of the parent's content area.</summary>
    TextTop = 3,
    /// <summary>Its bottom at the bottom of the parent's content area.</summary>
    TextBottom = 4,
    /// <summary>Its middle at the parent's baseline plus half its x-height (half its font size).</summary>
    Middle = 5,
    /// <summary>Its top (with what it holds) at the line box's top, once the rest has set the line's height.</summary>
    Top = 6,
    /// <summary>Its bottom at the line box's bottom.</summary>
    Bottom = 7,
    /// <summary>Raised by <see cref="UiStyle.VerticalAlignValue"/>.</summary>
    Length = 8,
    /// <summary>Raised by <see cref="UiStyle.VerticalAlignValue"/> percent of its own line height (its strut's).</summary>
    Percent = 9,
}

/// <summary>What a text leaf's <see cref="UiStyle.LineHeight"/> is (<c>LF_UI_LINE_HEIGHT_*</c>, document ABI 11).</summary>
public enum UiLineHeightUnit : uint
{
    /// <summary><c>normal</c>: the font's ascent - descent + line gap, scaled; <see cref="UiStyle.LineHeight"/> is 0.</summary>
    Normal = 0,
    /// <summary>A multiple of <see cref="UiStyle.FontSize"/> (0 is lines of no height).</summary>
    Number = 1,
    /// <summary>A length.</summary>
    Length = 2,
}

/// <summary>Whether a node takes focus (<c>LF_UI_FOCUS_*</c>).</summary>
public enum UiFocus : uint
{
    /// <summary>Takes no focus.</summary>
    None = 0,
    /// <summary>Takes focus, at <see cref="UiStyle.TabIndex"/> in the sequential order.</summary>
    Focusable = 1,
}

/// <summary>Accessibility roles (<c>LF_UI_ROLE_*</c>), a subset of ARIA's.</summary>
public enum UiRole : uint
{
    /// <summary>A generic container, or presentation.</summary>
    None = 0,
    /// <summary>A button.</summary>
    Button = 1,
    /// <summary>A check box.</summary>
    Checkbox = 2,
    /// <summary>A radio button.</summary>
    Radio = 3,
    /// <summary>An on/off switch.</summary>
    Switch = 4,
    /// <summary>A link.</summary>
    Link = 5,
    /// <summary>Static text.</summary>
    Text = 6,
    /// <summary>An editable text field.</summary>
    TextField = 7,
    /// <summary>A heading.</summary>
    Heading = 8,
    /// <summary>An image.</summary>
    Image = 9,
    /// <summary>A list.</summary>
    List = 10,
    /// <summary>A list item.</summary>
    ListItem = 11,
    /// <summary>A group.</summary>
    Group = 12,
    /// <summary>A dialog.</summary>
    Dialog = 13,
    /// <summary>A slider.</summary>
    Slider = 14,
    /// <summary>A progress bar.</summary>
    ProgressBar = 15,
    /// <summary>A tab.</summary>
    Tab = 16,
    /// <summary>A list of tabs.</summary>
    TabList = 17,
    /// <summary>A tab's panel.</summary>
    TabPanel = 18,
    /// <summary>A menu.</summary>
    Menu = 19,
    /// <summary>A menu item.</summary>
    MenuItem = 20,
    /// <summary>A scrolling area.</summary>
    ScrollArea = 21,
}

/// <summary>Accessibility state bits (<c>LF_UI_ACCESS_*</c>).</summary>
[Flags]
public enum UiAccess : uint
{
    /// <summary>No state.</summary>
    None = 0,
    /// <summary>Not operable: takes no focus.</summary>
    Disabled = 1 << 0,
    /// <summary>Checked.</summary>
    Checked = 1 << 1,
    /// <summary>Tri-state, between checked and unchecked.</summary>
    Mixed = 1 << 2,
    /// <summary>Selected.</summary>
    Selected = 1 << 3,
    /// <summary>Can expand.</summary>
    Expandable = 1 << 4,
    /// <summary>Expanded.</summary>
    Expanded = 1 << 5,
    /// <summary>Hidden from assistive technologies with its subtree, still drawn.</summary>
    Hidden = 1 << 6,
    /// <summary>Read-only.</summary>
    ReadOnly = 1 << 7,
    /// <summary>Required.</summary>
    Required = 1 << 8,
    /// <summary>Reported by the accessibility tree only: the node takes focus. A style with it is malformed.</summary>
    Focusable = 1 << 16,
    /// <summary>Reported by the accessibility tree only: the node is focused. A style with it is malformed.</summary>
    Focused = 1 << 17,
}

/// <summary>Corner radii of the border box in points (<c>lf_ui_corners</c>, 32 bytes): circular corners.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiCorners(double TopLeft, double TopRight, double BottomRight, double BottomLeft)
{
    /// <summary>The same radius at every corner.</summary>
    public static UiCorners All(double radius) => new(radius, radius, radius, radius);
}

/// <summary>Unit of a <see cref="UiLength"/> (<c>LF_UI_LENGTH_*</c>).</summary>
public enum UiLengthUnit : uint
{
    /// <summary>Automatic; the value is zero.</summary>
    Auto = 0,
    /// <summary>Device-independent points.</summary>
    Points = 1,
    /// <summary>0 to 100 of the containing block (margins and padding: of its width).</summary>
    Percent = 2,
    /// <summary>Document ABI 23, sizes, their limits and the flex basis only (value 0): the min-content size.</summary>
    MinContent = 3,
    /// <summary>The max-content size.</summary>
    MaxContent = 4,
    /// <summary>The max-content size within the room the containing block leaves, never under the min-content one.
    /// </summary>
    FitContent = 5,
    /// <summary>The room the containing block leaves (<c>-webkit-fill-available</c>).</summary>
    Stretch = 6,
    /// <summary>
    /// Document ABI 41: <c>calc()</c> of a length and a percentage, both taken as floats (Chromium's
    /// <c>PixelsAndPercent</c>): <see cref="UiLength.Value"/> px plus <see cref="UiLength.CalcPercent"/> (0 to 100) of
    /// the percentage's reference, never below 0 for a size, a limit, the flex basis, a gap or padding.
    /// </summary>
    Calc = 7,
    /// <summary>
    /// Document ABI 51: <c>min()</c> of a <c>calc()</c> and a length (<see cref="UiLength.Min"/>), evaluated in floats
    /// as Chromium does.
    /// </summary>
    Min = 8,
    /// <summary><c>max()</c> of a <c>calc()</c> and a length (<see cref="UiLength.Max"/>).</summary>
    Max = 9,
    /// <summary><c>clamp()</c> of a percentage between two lengths (<see cref="UiLength.Clamp"/>).</summary>
    Clamp = 10,
    /// <summary>
    /// Document ABI 52: <c>calc-size()</c> of a size keyword (<c>LF_UI_LENGTH_SIZE</c>; sizes and their limits only),
    /// or-ed with the keyword's number (bits 8 to 11) and its bound's (bits 12 to 15).
    /// </summary>
    Size = 11,
}

/// <summary>A CSS length (<c>lf_ui_length</c>, 16 bytes). The default value is <see cref="Auto"/>.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiLength
{
    /// <summary>Unit.</summary>
    public readonly UiLengthUnit Unit;
    private readonly uint _reserved;
    /// <summary>Value in <see cref="Unit"/>; zero for <see cref="UiLengthUnit.Auto"/>.</summary>
    public readonly double Value;

    private UiLength(UiLengthUnit unit, double value, uint reserved = 0)
    {
        Unit = unit;
        _reserved = reserved;
        Value = value;
    }

    /// <summary>
    /// The percentage part of a <see cref="UiLengthUnit.Calc"/>, <see cref="UiLengthUnit.Min"/>,
    /// <see cref="UiLengthUnit.Max"/> or <see cref="UiLengthUnit.Clamp"/> length (0 to 100); 0 for the others.
    /// </summary>
    public float CalcPercent => Unit is >= UiLengthUnit.Calc and <= UiLengthUnit.Clamp ? BitConverter.UInt32BitsToSingle(_reserved) : 0;

    /// <summary>Automatic.</summary>
    public static UiLength Auto => default;

    /// <summary>Zero points.</summary>
    public static UiLength Zero => Points(0);

    /// <summary>A length in points.</summary>
    public static UiLength Points(double value) => new(UiLengthUnit.Points, value);

    /// <summary>A percentage, 0 to 100 (not 0 to 1).</summary>
    public static UiLength Percent(double value) => new(UiLengthUnit.Percent, value);

    /// <summary>
    /// <c>calc(px + percent%)</c> (document ABI 41): both parts kept as floats, as Chromium keeps them.
    /// </summary>
    public static UiLength Calc(float px, float percent) =>
        new(UiLengthUnit.Calc, px, BitConverter.SingleToUInt32Bits(percent));

    /// <summary><c>min(px + percent%, limit)</c> (document ABI 51).</summary>
    public static UiLength Min(float px, float percent, float limit) => Bounded(UiLengthUnit.Min, px, percent, limit);

    /// <summary><c>max(px + percent%, limit)</c> (document ABI 51).</summary>
    public static UiLength Max(float px, float percent, float limit) => Bounded(UiLengthUnit.Max, px, percent, limit);

    /// <summary><c>clamp(least, percent%, most)</c> (document ABI 51).</summary>
    public static UiLength Clamp(float least, float percent, float most) => Bounded(UiLengthUnit.Clamp, least, percent, most);

    /// <summary>Two lengths as floats in <see cref="Value"/>'s bits: <paramref name="px"/> in the low half.</summary>
    private static UiLength Bounded(UiLengthUnit unit, float px, float percent, float limit) =>
        new(
            unit,
            BitConverter.UInt64BitsToDouble((ulong)BitConverter.SingleToUInt32Bits(limit) << 32 | BitConverter.SingleToUInt32Bits(px)),
            BitConverter.SingleToUInt32Bits(percent));

    /// <summary><c>min-content</c> (document ABI 23; sizes, their limits and the flex basis only).</summary>
    public static UiLength MinContent => new(UiLengthUnit.MinContent, 0);

    /// <summary><c>max-content</c>.</summary>
    public static UiLength MaxContent => new(UiLengthUnit.MaxContent, 0);

    /// <summary><c>fit-content</c>.</summary>
    public static UiLength FitContent => new(UiLengthUnit.FitContent, 0);

    /// <summary><c>stretch</c> (<c>-webkit-fill-available</c>).</summary>
    public static UiLength Stretch => new(UiLengthUnit.Stretch, 0);
}

/// <summary>Physical edge lengths (<c>lf_ui_edge_lengths</c>, 64 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiEdgeLengths
{
    /// <summary>Left edge.</summary>
    public readonly UiLength Left;
    /// <summary>Top edge.</summary>
    public readonly UiLength Top;
    /// <summary>Right edge.</summary>
    public readonly UiLength Right;
    /// <summary>Bottom edge.</summary>
    public readonly UiLength Bottom;

    /// <summary>Edges in CSS physical order.</summary>
    public UiEdgeLengths(UiLength left, UiLength top, UiLength right, UiLength bottom)
    {
        Left = left;
        Top = top;
        Right = right;
        Bottom = bottom;
    }

    /// <summary>Zero points on every edge.</summary>
    public static UiEdgeLengths Zero => All(UiLength.Zero);

    /// <summary>Automatic on every edge.</summary>
    public static UiEdgeLengths Auto => default;

    /// <summary>The same length on every edge.</summary>
    public static UiEdgeLengths All(UiLength length) => new(length, length, length, length);
}

/// <summary>Physical edge sizes in points (<c>lf_ui_edges</c>, 32 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiEdges
{
    /// <summary>Left edge.</summary>
    public readonly double Left;
    /// <summary>Top edge.</summary>
    public readonly double Top;
    /// <summary>Right edge.</summary>
    public readonly double Right;
    /// <summary>Bottom edge.</summary>
    public readonly double Bottom;

    /// <summary>Edges in CSS physical order.</summary>
    public UiEdges(double left, double top, double right, double bottom)
    {
        Left = left;
        Top = top;
        Right = right;
        Bottom = bottom;
    }

    /// <summary>The same size on every edge.</summary>
    public static UiEdges All(double size) => new(size, size, size, size);
}

/// <summary>
/// A node's resolved flexbox style, paint, content and semantics (<c>lf_ui_style</c>, 784 bytes, document ABI 21): the fields of
/// LilyFrame.Layout's <c>LayoutStyle</c>; the paint (<see cref="Rgba"/>, <see cref="BorderRgba"/>,
/// <see cref="Radii"/>, <see cref="TextRgba"/>), which never affects layout; and the content: none, a measured leaf
/// (<see cref="ContentKind"/> and <see cref="Content"/>), or a text leaf (<see cref="SetText"/>). Start from
/// <see cref="Initial"/>:
/// a zeroed record is not the initial style (its margins are auto, its shrink is 0 and its
/// <see cref="AlignItems"/> is <see cref="UiAlign.Auto"/>, which is invalid).
/// </summary>
/// <remarks>
/// Rust validates the style of every node of a batch's final tree as L5 does, and refuses the batch with
/// <see cref="UiDocumentStatus.InvalidStyle"/> otherwise: every number is finite; grow, shrink, border,
/// padding, gaps and every size are nonnegative (margins and insets may be negative); <see cref="AspectRatio"/>
/// is 0 (none), positive, or negative for a natural ratio; <see cref="AlignItems"/> is not <see cref="UiAlign.Auto"/>.
/// </remarks>
[StructLayout(LayoutKind.Sequential)]
public record struct UiStyle
{
    /// <summary>Outer display type.</summary>
    public UiDisplay Display;
    /// <summary>Main axis.</summary>
    public UiFlexDirection Direction;
    /// <summary>Line breaking.</summary>
    public UiFlexWrap Wrap;
    /// <summary>Main-axis distribution.</summary>
    public UiJustifyContent JustifyContent;
    /// <summary>Default cross-axis alignment of the children; never <see cref="UiAlign.Auto"/>.</summary>
    public UiAlign AlignItems;
    /// <summary>Cross-axis alignment of this node in its parent.</summary>
    public UiAlign AlignSelf;
    /// <summary>Cross-axis distribution of lines.</summary>
    public UiAlignContent AlignContent;
    /// <summary>Positioning scheme.</summary>
    public UiPosition Position;
    /// <summary>Overflow behaviour.</summary>
    public UiOverflow Overflow;
    /// <summary>Box that sizes, basis and aspect ratio apply to.</summary>
    public UiBoxSizing BoxSizing;
    /// <summary>Stable ascending visual order; the painter order keeps the child order.</summary>
    public int Order;
    /// <summary>Background, packed straight 0xRRGGBBAA; never affects layout.</summary>
    public uint Rgba;
    /// <summary>Flex grow factor.</summary>
    public double Grow;
    /// <summary>Flex shrink factor.</summary>
    public double Shrink;
    /// <summary>Preferred width / height. Zero means none. A negative value encodes the natural content-box ratio by magnitude.</summary>
    public double AspectRatio;
    /// <summary>Flex basis.</summary>
    public UiLength Basis;
    /// <summary>Preferred width.</summary>
    public UiLength Width;
    /// <summary>Preferred height.</summary>
    public UiLength Height;
    /// <summary>Minimum width; auto is the automatic minimum size.</summary>
    public UiLength MinWidth;
    /// <summary>Minimum height; auto is the automatic minimum size.</summary>
    public UiLength MinHeight;
    /// <summary>Maximum width; auto is none.</summary>
    public UiLength MaxWidth;
    /// <summary>Maximum height; auto is none.</summary>
    public UiLength MaxHeight;
    /// <summary>
    /// Gap between lines of a row container, or items of a column container; auto is <c>normal</c> (none; in a subgrid's
    /// subgridded axis, its parent grid's gap).
    /// </summary>
    public UiLength RowGap;
    /// <summary>Gap between items of a row container, or lines of a column container; auto is <c>normal</c>.</summary>
    public UiLength ColumnGap;
    /// <summary>Padding.</summary>
    public UiEdgeLengths Padding;
    /// <summary>Margins; auto margins absorb free space.</summary>
    public UiEdgeLengths Margin;
    /// <summary>Insets of a relative or absolute node.</summary>
    public UiEdgeLengths Inset;
    /// <summary>Border widths.</summary>
    public UiEdges Border;
    /// <summary>Whether the node is a measured leaf (<see cref="UiContentKind.Measured"/>) sized by the measurer.</summary>
    public UiContentKind ContentKind;
    /// <summary>How a block container places its children in the inline axis; patched with
    /// <see cref="UiStyleFields.AlignItems"/>.</summary>
    public UiJustify JustifyItems;
    /// <summary>
    /// The host's key for a measured leaf's content, passed back to <see cref="IUiMeasurer"/>; zero otherwise. The
    /// document keeps the measurer's answers for a leaf until its style or this key changes: give changed content a
    /// new key.
    /// </summary>
    public ulong Content;
    /// <summary>Border color, every side (the widths are <see cref="Border"/>); never affects layout.</summary>
    public uint BorderRgba;
    /// <summary>Color of a text leaf's glyphs; never affects layout.</summary>
    public uint TextRgba;
    /// <summary>Corner radii of the border box; never affect layout.</summary>
    public UiCorners Radii;
    /// <summary>A text leaf's font: a number from <see cref="RustUiDocument.AddFont"/>.</summary>
    public uint Font;
    /// <summary>A text leaf's string: its first byte in the batch's text.</summary>
    public uint TextOffset;
    /// <summary>A text leaf's string: its length in bytes.</summary>
    public uint TextLength;
    /// <summary>How a block-level box is placed in its block container's inline axis; patched with
    /// <see cref="UiStyleFields.AlignSelf"/>.</summary>
    public UiJustify JustifySelf;
    /// <summary>A text leaf's font size, zero (CSS <c>font-size: 0</c>, document ABI 40) or positive.</summary>
    public double FontSize;
    /// <summary>A text leaf's line height, zero or positive, as <see cref="LineHeightUnit"/> says: 0 for
    /// <c>normal</c>, a multiple of <see cref="FontSize"/>, or a length.</summary>
    public double LineHeight;
    /// <summary>A text leaf's letter spacing, after every character; may be negative.</summary>
    public double LetterSpacing;
    /// <summary>Whether the node takes focus (<see cref="UiSemanticFields.Focus"/>).</summary>
    public UiFocus Focus;
    /// <summary>
    /// A focusable node's place in the sequential (Tab) order, as HTML's <c>tabindex</c>: negative is skipped by Tab,
    /// 0 comes in tree order after the positive ones, which come first by value; 0 when not focusable.
    /// </summary>
    public int TabIndex;
    /// <summary>The accessibility role (<see cref="UiSemanticFields.Role"/>).</summary>
    public UiRole Role;
    /// <summary>Accessibility states; <see cref="UiAccess.Disabled"/> also keeps the node from taking focus.</summary>
    public UiAccess Access;
    /// <summary>The accessible name: its first byte in the batch's text (<see cref="SetLabel"/>).</summary>
    public uint LabelOffset;
    /// <summary>The accessible name's length in bytes; 0 is no name of its own.</summary>
    public uint LabelLength;
    /// <summary>
    /// The width of the box's scrollbars, finite and nonnegative, patched with <see cref="UiStyleFields.Overflow"/>
    /// (document ABI 9): <see cref="UiOverflow.Scroll"/> reserves it on both axes (the vertical bar's from the width,
    /// the horizontal bar's from the height), <see cref="UiOverflow.Auto"/> on an axis whose content overflows. Given
    /// sizes keep their size and the content box shrinks; automatic sizes grow by it. 0 for none.
    /// </summary>
    public double ScrollbarWidth;
    /// <summary>A text leaf's white space (document ABI 11), patched with <see cref="UiStyleFields.Content"/>.</summary>
    public UiWhiteSpace WhiteSpace;
    /// <summary>A text leaf's alignment (document ABI 11), patched with <see cref="UiStyleFields.Content"/>; paint
    /// only.</summary>
    public UiTextAlign TextAlign;
    /// <summary>What <see cref="LineHeight"/> is (document ABI 11), patched with <see cref="UiStyleFields.Content"/>.</summary>
    public UiLineHeightUnit LineHeightUnit;
    /// <summary>Whether <see cref="ZIndex"/> is <c>auto</c> or an integer (document ABI 12), patched with
    /// <see cref="UiStyleFields.Position"/>; paint and hit-testing only (<see cref="SetZIndex"/>).</summary>
    public UiZIndexKind ZIndexKind;
    /// <summary>CSS <c>z-index</c> when <see cref="ZIndexKind"/> is <see cref="UiZIndexKind.Integer"/>, else 0: the
    /// layer of the stacking context a positioned box or a flex item makes (CSS 2 Appendix E).</summary>
    public int ZIndex;
    /// <summary>CSS <c>vertical-align</c> of an inline-level box (document ABI 14), patched with
    /// <see cref="UiStyleFields.AlignSelf"/> (<see cref="SetVerticalAlign"/>).</summary>
    public UiVerticalAlign VerticalAlign;
    /// <summary>The length (<see cref="UiVerticalAlign.Length"/>) or percentage (<see cref="UiVerticalAlign.Percent"/>)
    /// of <see cref="VerticalAlign"/>; 0 for the keywords.</summary>
    public double VerticalAlignValue;
    /// <summary>A table's <c>table-layout</c> (document ABI 15), patched with <see cref="UiStyleFields.Display"/>.</summary>
    public UiTableLayout TableLayout;
    /// <summary>A table's <c>border-collapse</c>, patched with <see cref="UiStyleFields.Display"/>.</summary>
    public UiBorderCollapse BorderCollapse;
    /// <summary>A table's <c>border-spacing</c> across, finite and nonnegative, patched with <see cref="UiStyleFields.Display"/>.</summary>
    public double BorderSpacingX;
    /// <summary>A table's <c>border-spacing</c> down.</summary>
    public double BorderSpacingY;
    /// <summary>A caption's <c>caption-side</c>, patched with <see cref="UiStyleFields.Display"/>.</summary>
    public UiCaptionSide CaptionSide;
    /// <summary>A cell's <c>colspan</c> (a column's or column group's <c>span</c>); 0 is 1, at most 1000.</summary>
    public uint ColumnSpan;
    /// <summary>A cell's <c>rowspan</c>; 0 is 1, at most 65534.</summary>
    public uint RowSpan;
    /// <summary>CSS <c>direction</c> (document ABI 27), patched with <see cref="UiStyleFields.Display"/>.</summary>
    public UiTextDirection TextDirection;
    /// <summary>A grid container's <c>grid-template-columns</c> (document ABI 16): a range of the batch's text in the
    /// syntax of <c>lilyframe_ui.h</c> (<see cref="SetGridTemplate"/>), patched with <see cref="UiStyleFields.Display"/>,
    /// as every grid field.</summary>
    public uint GridTemplateColumnsOffset;
    /// <summary>Its length; 0 for none.</summary>
    public uint GridTemplateColumnsLength;
    /// <summary><c>grid-template-rows</c>.</summary>
    public uint GridTemplateRowsOffset;
    /// <summary>Its length.</summary>
    public uint GridTemplateRowsLength;
    /// <summary><c>grid-template-areas</c>.</summary>
    public uint GridTemplateAreasOffset;
    /// <summary>Its length.</summary>
    public uint GridTemplateAreasLength;
    /// <summary><c>grid-auto-columns</c> (none is <c>auto</c>).</summary>
    public uint GridAutoColumnsOffset;
    /// <summary>Its length.</summary>
    public uint GridAutoColumnsLength;
    /// <summary><c>grid-auto-rows</c>.</summary>
    public uint GridAutoRowsOffset;
    /// <summary>Its length.</summary>
    public uint GridAutoRowsLength;
    /// <summary>A grid container's <c>grid-auto-flow</c>.</summary>
    public UiGridFlow GridAutoFlow;
    /// <summary>
    /// What the display list draws besides the box (document ABI 43): <see cref="UiPaintFlags.Outline"/> gives the node
    /// a <see cref="UiPaintKind.Outline"/> command. Patched with <see cref="UiStyleFields.Rgba"/>; paint only.
    /// </summary>
    public UiPaintFlags PaintFlags;
    /// <summary>A grid item's <c>grid-row-start</c>.</summary>
    public UiGridLine GridRowStart;
    /// <summary>Its <c>grid-row-end</c>.</summary>
    public UiGridLine GridRowEnd;
    /// <summary>Its <c>grid-column-start</c>.</summary>
    public UiGridLine GridColumnStart;
    /// <summary>Its <c>grid-column-end</c>.</summary>
    public UiGridLine GridColumnEnd;
    /// <summary>CSS <c>cursor</c> (document ABI 17), patched with <see cref="UiSemanticFields.Pointer"/> as the three
    /// fields after it; the core inherits it and resolves <c>auto</c> (<see cref="RustUiDocument.CursorAt"/>).</summary>
    public UiCursor Cursor;
    /// <summary>An image the host registered for the cursor, 0 for none; <see cref="Cursor"/> stands in for it (it needs
    /// one).</summary>
    public uint CursorImage;
    /// <summary>CSS <c>user-select</c>.</summary>
    public UiUserSelect UserSelect;
    /// <summary>Editable content, <c>pointer-events: none</c>.</summary>
    public UiPointerFlags Pointer;
    /// <summary>CSS <c>margin-trim</c> (document ABI 20), patched with <see cref="Margin"/>.</summary>
    public UiMarginTrim MarginTrim;
    /// <summary>CSS <c>writing-mode</c> (document ABI 25), patched with <see cref="UiStyleFields.Display"/>.</summary>
    public UiWritingMode WritingMode;
    /// <summary>CSS <c>float</c> (document ABI 21), patched with <see cref="Position"/>.</summary>
    public UiFloat Float;
    /// <summary>CSS <c>clear</c> (document ABI 21), patched with <see cref="Position"/>.</summary>
    public UiClear Clear;
    /// <summary>CSS <c>contain</c>'s size containment (document ABI 29), patched with <see cref="UiStyleFields.Display"/>.</summary>
    public UiContain Contain;
    /// <summary>
    /// <c>-webkit-line-clamp</c> (document ABI 32) of a <c>display: -webkit-box; -webkit-box-orient: vertical</c> box (sent
    /// as <see cref="UiDisplay.FlowRoot"/>): with an automatic height it ends after this many line boxes; 0 for none.
    /// Patched with <see cref="UiStyleFields.Display"/>.
    /// </summary>
    public uint LineClamp;
    /// <summary>CSS <c>contain-intrinsic-size</c>: points, or <see cref="UiLength.Auto"/> for none, patched with
    /// <see cref="UiStyleFields.Display"/>.</summary>
    public UiLength ContainIntrinsicWidth;
    /// <summary>See <see cref="ContainIntrinsicWidth"/>.</summary>
    public UiLength ContainIntrinsicHeight;
    /// <summary>
    /// CSS <c>transform</c> (document ABI 37), with <c>transform-origin</c>, <c>translate</c>, <c>rotate</c> and
    /// <c>scale</c> folded in: the default (all zero) for none; <see cref="UiTransform.Identity"/> is a transformation
    /// (document ABI 43). Patched with
    /// <see cref="UiStyleFields.Position"/>; paint and hit-testing only, the box a stacking context.
    /// </summary>
    public UiTransform Transform;
    /// <summary>
    /// CSS <c>text-indent</c> of a block container (document ABI 38): how far the first line of its content starts in,
    /// points or a percentage of its width (any sign), <see cref="UiLength.Auto"/> for none. Patched with
    /// <see cref="UiStyleFields.Content"/>, beside its strut fields.
    /// </summary>
    public UiLength TextIndent;
    /// <summary>
    /// CSS <c>word-spacing</c> of a text (document ABI 38): added after each space and no-break space, kept or collapsed;
    /// any sign. Patched with <see cref="UiStyleFields.Content"/>.
    /// </summary>
    public double WordSpacing;
    /// <summary>
    /// CSS <c>font-kerning</c> of a text (document ABI 39): <see cref="UiFontKerning.None"/> sets it without the font's
    /// kerning pairs. Patched with <see cref="UiStyleFields.Content"/>.
    /// </summary>
    public UiFontKerning FontKerning;
    /// <summary>
    /// CSS <c>overflow-wrap</c> and <c>word-break</c> of a text (document ABI 41): one value of each, or-ed. Patched
    /// with <see cref="UiStyleFields.Content"/>.
    /// </summary>
    public UiTextFlags TextFlags;
    /// <summary>
    /// CSS <c>orphans</c> of a block container (document ABI 45): the fewest lines of it a column break may leave
    /// before it, inherited, from 1 (clamped to 65 535); 0 is the initial 2. Patched with <see cref="UiStyleFields.Display"/>.
    /// </summary>
    public ushort Orphans;
    /// <summary>
    /// CSS <c>widows</c> of a block container (document ABI 45): the fewest lines of it a column break may leave after
    /// it, as <see cref="Orphans"/>. Patched with <see cref="UiStyleFields.Display"/>.
    /// </summary>
    public ushort Widows;
    /// <summary>
    /// Where an inline-level box finds its baseline in its line (document ABI 45), from Blink's user agent style of the
    /// form controls, not settable by authors. Patched with <see cref="UiStyleFields.Display"/>.
    /// </summary>
    public UiBaselineFlags BaselineFlags;
    /// <summary>
    /// The corners' vertical radii (document ABI 45), <see cref="Radii"/> keeping the horizontal ones: CSS
    /// <c>border-radius: 10px / 20px</c>, the longhands' two values, a percentage of the box's height. A corner's 0 takes
    /// its horizontal radius (a circular corner, as before). Patched with <see cref="UiStyleFields.Radii"/>.
    /// </summary>
    public UiCorners RadiiY;

    /// <summary>
    /// Sets a grid container's strings, ranges of the batch's text (from <see cref="UiBatchText.Append(string)"/>; an
    /// empty range for none): its <c>grid-template-columns</c>, <c>-rows</c>, <c>grid-template-areas</c>,
    /// <c>grid-auto-columns</c> and <c>-rows</c>, in the syntax of <c>lilyframe_ui.h</c> (lengths in pixels:
    /// <c>"[a] 1fr repeat(auto-fill, minmax(100px, 1fr))"</c>, areas <c>"\"head head\" \"nav main\""</c>).
    /// </summary>
    public void SetGridTemplate(UiTextRange columns, UiTextRange rows, UiTextRange areas = default,
        UiTextRange autoColumns = default, UiTextRange autoRows = default)
    {
        (GridTemplateColumnsOffset, GridTemplateColumnsLength) = Range(columns);
        (GridTemplateRowsOffset, GridTemplateRowsLength) = Range(rows);
        (GridTemplateAreasOffset, GridTemplateAreasLength) = Range(areas);
        (GridAutoColumnsOffset, GridAutoColumnsLength) = Range(autoColumns);
        (GridAutoRowsOffset, GridAutoRowsLength) = Range(autoRows);

        static (uint, uint) Range(UiTextRange range) => (range.Length == 0 ? 0 : range.Offset, range.Length);
    }

    /// <summary>
    /// Names the node for assistive technologies: <paramref name="label"/>, a range of the batch's text (from
    /// <see cref="UiBatchText.Append(string)"/>); patch <see cref="UiSemanticFields.Label"/> to change it.
    /// </summary>
    public void SetLabel(UiTextRange label)
    {
        LabelOffset = label.Length == 0 ? 0 : label.Offset;
        LabelLength = label.Length;
    }

    /// <summary>Sets CSS <c>vertical-align</c>: a keyword, or a length or percentage with its value.</summary>
    public void SetVerticalAlign(UiVerticalAlign align, double value = 0)
    {
        VerticalAlign = align;
        VerticalAlignValue = align is UiVerticalAlign.Length or UiVerticalAlign.Percent ? value : 0;
    }

    /// <summary>Sets CSS <c>z-index</c>: <c>null</c> is <c>auto</c>.</summary>
    public void SetZIndex(int? zIndex)
    {
        ZIndexKind = zIndex.HasValue ? UiZIndexKind.Integer : UiZIndexKind.Auto;
        ZIndex = zIndex ?? 0;
    }

    /// <summary>Makes the node take focus with <paramref name="tabIndex"/> (see <see cref="TabIndex"/>).</summary>
    public void SetFocusable(int tabIndex = 0)
    {
        Focus = UiFocus.Focusable;
        TabIndex = tabIndex;
    }

    /// <summary>
    /// Gives this block container a strut (document ABI 13): every line it lays out starts as tall as an empty line
    /// of <paramref name="font"/> set with <paramref name="style"/>, as CSS's line boxes do; <see cref="TextAlign"/>
    /// places its lines. On an inline box (<see cref="UiDisplay.Inline"/>), it is the box's own font: its background
    /// and borders go around that font's content area. Font 0 is no strut (only the alignment). Patch
    /// <see cref="UiStyleFields.Content"/> to change it. A line height of 0 in <paramref name="style"/> is
    /// <c>normal</c>, as in <see cref="SetText"/>.
    /// </summary>
    public void SetStrut(uint font, in UiTextStyle style)
    {
        ContentKind = UiContentKind.None;
        Content = 0;
        Font = font;
        TextOffset = 0;
        TextLength = 0;
        FontSize = style.FontSize;
        LineHeight = style.LineHeight == 0 ? 0 : style.LineHeight;
        LineHeightUnit = style.LineHeight == 0 ? UiLineHeightUnit.Normal : UiLineHeightUnit.Number;
        LetterSpacing = style.LetterSpacing;
    }

    /// <summary>
    /// Makes this node a text leaf: <paramref name="text"/> (a range of the batch's text, from
    /// <see cref="UiBatchText.Append"/>) set in <paramref name="font"/> with <paramref name="style"/>. The document copies
    /// the string, measures it and paints its lines; patch <see cref="UiStyleFields.Content"/> to change it. A line height
    /// of 0 in <paramref name="style"/> is <c>normal</c>, as the text ABI reads it; for lines of no height, set
    /// <see cref="LineHeightUnit"/> to <see cref="UiLineHeightUnit.Number"/> afterwards. <see cref="WhiteSpace"/> and
    /// <see cref="TextAlign"/> are left as they are.
    /// </summary>
    public void SetText(uint font, UiTextRange text, in UiTextStyle style)
    {
        ContentKind = UiContentKind.Text;
        Content = 0;
        Font = font;
        TextOffset = text.Offset;
        TextLength = text.Length;
        FontSize = style.FontSize;
        LineHeight = style.LineHeight == 0 ? 0 : style.LineHeight;
        LineHeightUnit = style.LineHeight == 0 ? UiLineHeightUnit.Normal : UiLineHeightUnit.Number;
        LetterSpacing = style.LetterSpacing;
    }

    private static readonly UiStyle INITIAL = new()
    {
        AlignItems = UiAlign.Stretch,
        AlignContent = UiAlignContent.Stretch,
        Shrink = 1,
        RowGap = UiLength.Zero,
        ColumnGap = UiLength.Zero,
        Padding = UiEdgeLengths.Zero,
        Margin = UiEdgeLengths.Zero,
    };

    /// <summary>
    /// The CSS initial style, equal to a default <c>LayoutStyle</c>: a row flex container, stretch alignment,
    /// shrink 1, automatic sizes and insets, zero gaps, padding, margins and borders, color 0.
    /// </summary>
    public static UiStyle Initial => INITIAL;

    /// <summary>This style with every member outside <paramref name="fields"/> zeroed, as patches carry it.</summary>
    internal readonly UiStyle Masked(UiStyleFields fields, UiSemanticFields semantics = UiSemanticFields.None)
    {
        UiStyle masked = default;
        if ((fields & UiStyleFields.Display) != 0)
        {
            masked.Display = Display;
            masked.WritingMode = WritingMode;
            masked.TextDirection = TextDirection;
            masked.Contain = Contain;
            masked.Orphans = Orphans;
            masked.Widows = Widows;
            masked.BaselineFlags = BaselineFlags;
            masked.ContainIntrinsicWidth = ContainIntrinsicWidth;
            masked.ContainIntrinsicHeight = ContainIntrinsicHeight;
            masked.TableLayout = TableLayout;
            masked.BorderCollapse = BorderCollapse;
            masked.BorderSpacingX = BorderSpacingX;
            masked.BorderSpacingY = BorderSpacingY;
            masked.CaptionSide = CaptionSide;
            masked.ColumnSpan = ColumnSpan;
            masked.RowSpan = RowSpan;
            masked.GridTemplateColumnsOffset = GridTemplateColumnsOffset;
            masked.GridTemplateColumnsLength = GridTemplateColumnsLength;
            masked.GridTemplateRowsOffset = GridTemplateRowsOffset;
            masked.GridTemplateRowsLength = GridTemplateRowsLength;
            masked.GridTemplateAreasOffset = GridTemplateAreasOffset;
            masked.GridTemplateAreasLength = GridTemplateAreasLength;
            masked.GridAutoColumnsOffset = GridAutoColumnsOffset;
            masked.GridAutoColumnsLength = GridAutoColumnsLength;
            masked.GridAutoRowsOffset = GridAutoRowsOffset;
            masked.GridAutoRowsLength = GridAutoRowsLength;
            masked.GridAutoFlow = GridAutoFlow;
            masked.GridRowStart = GridRowStart;
            masked.GridRowEnd = GridRowEnd;
            masked.GridColumnStart = GridColumnStart;
            masked.GridColumnEnd = GridColumnEnd;
        }
        if ((fields & UiStyleFields.Direction) != 0) masked.Direction = Direction;
        if ((fields & UiStyleFields.Wrap) != 0) masked.Wrap = Wrap;
        if ((fields & UiStyleFields.JustifyContent) != 0) masked.JustifyContent = JustifyContent;
        if ((fields & UiStyleFields.AlignItems) != 0) {
            masked.AlignItems = AlignItems;
            masked.JustifyItems = JustifyItems;
        }
        if ((fields & UiStyleFields.AlignSelf) != 0) {
            masked.AlignSelf = AlignSelf;
            masked.JustifySelf = JustifySelf;
            masked.VerticalAlign = VerticalAlign;
            masked.VerticalAlignValue = VerticalAlignValue;
        }
        if ((fields & UiStyleFields.AlignContent) != 0) masked.AlignContent = AlignContent;
        if ((fields & UiStyleFields.Position) != 0) {
            masked.Position = Position;
            masked.Float = Float;
            masked.Clear = Clear;
            masked.ZIndexKind = ZIndexKind;
            masked.ZIndex = ZIndex;
            masked.Transform = Transform;
        }
        if ((fields & UiStyleFields.Overflow) != 0) {
            masked.Overflow = Overflow;
            masked.ScrollbarWidth = ScrollbarWidth;
        }
        if ((fields & UiStyleFields.BoxSizing) != 0) masked.BoxSizing = BoxSizing;
        if ((fields & UiStyleFields.Order) != 0) masked.Order = Order;
        if ((fields & UiStyleFields.Rgba) != 0)
        {
            masked.Rgba = Rgba;
            masked.PaintFlags = PaintFlags;
        }
        if ((fields & UiStyleFields.Grow) != 0) masked.Grow = Grow;
        if ((fields & UiStyleFields.Shrink) != 0) masked.Shrink = Shrink;
        if ((fields & UiStyleFields.AspectRatio) != 0) masked.AspectRatio = AspectRatio;
        if ((fields & UiStyleFields.Basis) != 0) masked.Basis = Basis;
        if ((fields & UiStyleFields.Width) != 0) masked.Width = Width;
        if ((fields & UiStyleFields.Height) != 0) masked.Height = Height;
        if ((fields & UiStyleFields.MinWidth) != 0) masked.MinWidth = MinWidth;
        if ((fields & UiStyleFields.MinHeight) != 0) masked.MinHeight = MinHeight;
        if ((fields & UiStyleFields.MaxWidth) != 0) masked.MaxWidth = MaxWidth;
        if ((fields & UiStyleFields.MaxHeight) != 0) masked.MaxHeight = MaxHeight;
        if ((fields & UiStyleFields.RowGap) != 0) masked.RowGap = RowGap;
        if ((fields & UiStyleFields.ColumnGap) != 0) masked.ColumnGap = ColumnGap;
        if ((fields & UiStyleFields.Padding) != 0) masked.Padding = Padding;
        if ((fields & UiStyleFields.Margin) != 0)
        {
            masked.Margin = Margin;
            masked.MarginTrim = MarginTrim;
        }
        if ((fields & UiStyleFields.Inset) != 0) masked.Inset = Inset;
        if ((fields & UiStyleFields.Border) != 0) masked.Border = Border;
        if ((fields & UiStyleFields.Content) != 0)
        {
            masked.ContentKind = ContentKind;
            masked.Content = Content;
            masked.Font = Font;
            masked.TextOffset = TextOffset;
            masked.TextLength = TextLength;
            masked.FontSize = FontSize;
            masked.LineHeight = LineHeight;
            masked.LetterSpacing = LetterSpacing;
            masked.WordSpacing = WordSpacing;
            masked.FontKerning = FontKerning;
            masked.TextFlags = TextFlags;
            masked.TextIndent = TextIndent;
            masked.WhiteSpace = WhiteSpace;
            masked.TextAlign = TextAlign;
            masked.LineHeightUnit = LineHeightUnit;
        }
        if ((fields & UiStyleFields.BorderRgba) != 0) masked.BorderRgba = BorderRgba;
        if ((fields & UiStyleFields.Radii) != 0)
        {
            masked.Radii = Radii;
            masked.RadiiY = RadiiY;
        }
        if ((fields & UiStyleFields.TextRgba) != 0) masked.TextRgba = TextRgba;
        if ((semantics & UiSemanticFields.Focus) != 0)
        {
            masked.Focus = Focus;
            masked.TabIndex = TabIndex;
        }
        if ((semantics & UiSemanticFields.Role) != 0)
        {
            masked.Role = Role;
            masked.Access = Access;
        }
        if ((semantics & UiSemanticFields.Label) != 0)
        {
            masked.LabelOffset = LabelOffset;
            masked.LabelLength = LabelLength;
        }
        if ((semantics & UiSemanticFields.Pointer) != 0)
        {
            masked.Cursor = Cursor;
            masked.CursorImage = CursorImage;
            masked.UserSelect = UserSelect;
            masked.Pointer = Pointer;
        }
        return masked;
    }
}
