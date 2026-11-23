using System.Collections.Immutable;

namespace LilyFrame.Model.Nodes;

/// <summary>
/// The registry of node kinds, as data: web element, ARIA role, native role name, children, props, events and
/// accessibility requirements. Native role names are platform-neutral; the native accessibility bridge maps them
/// to UIA / NSAccessibility / AT-SPI / Android roles later.
/// </summary>
public static class NodeKinds
{
    /// <summary>Props accepted by every kind (docs/spec.md §3.2).</summary>
    public static ImmutableArray<PropSpec> CommonProps { get; } = ImmutableArray.Create(
        new PropSpec("role", PropType.String, false, "Overrides the ARIA role; use only when the kind is not enough."),
        new PropSpec("label", PropType.String, false, "Accessible name (aria-label)."),
        new PropSpec("describedBy", PropType.String, false, "Key of a node describing this one (aria-describedby)."),
        new PropSpec("id", PropType.String, false, "Document-unique id, used by links and describedBy."),
        new PropSpec("hidden", PropType.Bool, false, "Removes the node from the accessibility tree (aria-hidden)."));

    private static readonly ImmutableArray<string> NO_EVENTS = ImmutableArray<string>.Empty;
    private static readonly ImmutableArray<string> POINTER_EVENTS = ImmutableArray.Create("click", "pointerEnter",
        "pointerLeave");
    private static readonly ImmutableArray<string> FOCUS_EVENTS = ImmutableArray.Create("focus", "blur");

    private static A11yRequirement AccessibleName(string kind) => new A11yRequirement(
        "accessible-name",
        $"A {kind} needs an accessible name.",
        A11ySatisfaction.AnyPropOrTextContent,
        ImmutableArray.Create("label"),
        $"give the {kind} visible text content, or a `label` prop when it only shows an icon");

    private static A11yRequirement LabelledField(string kind) => new A11yRequirement(
        "field-label",
        $"A {kind} needs a label that names what it asks for.",
        A11ySatisfaction.AnyProp,
        ImmutableArray.Create("label", "labelledBy"),
        $"add `label: \"…\"` to the {kind}, or `labelledBy` pointing at a visible Text");

    private static readonly ImmutableArray<NodeKindInfo> ALL = ImmutableArray.Create(
        Kind(NodeKind.Box, "div", null, "group", ChildPolicy.Any, false, POINTER_EVENTS),
        Kind(NodeKind.Row, "div", null, "group", ChildPolicy.Any, false, POINTER_EVENTS),
        Kind(NodeKind.Column, "div", null, "group", ChildPolicy.Any, false, POINTER_EVENTS),
        Kind(NodeKind.Stack, "div", null, "group", ChildPolicy.Any, false, POINTER_EVENTS),
        Kind(NodeKind.Text, "span", null, "staticText", ChildPolicy.Inline, false, NO_EVENTS,
            Prop("text", PropType.String, false, "The text run.")),
        Kind(NodeKind.Heading, "h{level}", "heading", "heading", ChildPolicy.Inline, false, NO_EVENTS,
            new PropSpec("level", PropType.Integer, true, "Heading level, 1 to 6.") { Min = 1, Max = 6 },
            Prop("text", PropType.String, false, "The heading text.")),
        Kind(NodeKind.Paragraph, "p", "paragraph", "staticText", ChildPolicy.Inline, false, NO_EVENTS,
            Prop("text", PropType.String, false, "The paragraph text.")),
        Kind(NodeKind.Link, "a", "link", "link", ChildPolicy.Inline, true, POINTER_EVENTS.AddRange(FOCUS_EVENTS),
            Prop("href", PropType.String, true, "Destination; a typed route or an absolute URL."),
            Prop("text", PropType.String, false, "The link text."),
            Prop("external", PropType.Bool, false, "Opens in the system browser / a new tab.")) with
        {
            A11y = ImmutableArray.Create(AccessibleName("Link")),
        },
        Kind(NodeKind.Image, "img", "img", "image", ChildPolicy.None, false, NO_EVENTS,
            Prop("src", PropType.String, true, "Image asset or URL."),
            Prop("alt", PropType.String, false, "Text alternative describing the image."),
            Prop("decorative", PropType.Bool, false, "True when the image carries no information (alt=\"\").")) with
        {
            A11y = ImmutableArray.Create(new A11yRequirement(
                "image-alt",
                "An Image needs a text alternative, or must be declared decorative.",
                A11ySatisfaction.AnyProp,
                ImmutableArray.Create("alt", "decorative"),
                "add `alt: \"what the image shows\"`, or `decorative: true` if it carries no information")),
        },
        Kind(NodeKind.Button, "button", "button", "button", ChildPolicy.Inline, true,
            POINTER_EVENTS.AddRange(FOCUS_EVENTS),
            Prop("text", PropType.String, false, "The button text."),
            Prop("disabled", PropType.Bool, false, "Disables activation; enables the :disabled style state."),
            new PropSpec("type", PropType.String, false, "Form behaviour.")
            {
                AllowedValues = ImmutableArray.Create("button", "submit", "reset"),
            }) with
        {
            A11y = ImmutableArray.Create(AccessibleName("Button")),
        },
        Kind(NodeKind.Input, "input", "textbox", "textField", ChildPolicy.None, true,
            FOCUS_EVENTS.AddRange(new[] { "input", "change", "submit" }),
            new PropSpec("type", PropType.String, false, "Input type.")
            {
                AllowedValues = ImmutableArray.Create("text", "email", "password", "number", "search", "tel", "url"),
            },
            Prop("value", PropType.String, false, "Current value."),
            Prop("placeholder", PropType.String, false, "Hint shown when empty; never a substitute for a label."),
            Prop("labelledBy", PropType.String, false, "Id of the visible Text naming the field."),
            Prop("disabled", PropType.Bool, false, "Disables input.")) with
        {
            A11y = ImmutableArray.Create(LabelledField("Input")),
        },
        Kind(NodeKind.TextArea, "textarea", "textbox", "textArea", ChildPolicy.None, true,
            FOCUS_EVENTS.AddRange(new[] { "input", "change" }),
            Prop("value", PropType.String, false, "Current value."),
            Prop("placeholder", PropType.String, false, "Hint shown when empty."),
            Prop("labelledBy", PropType.String, false, "Id of the visible Text naming the field."),
            new PropSpec("rows", PropType.Integer, false, "Visible rows.") { Min = 1 },
            Prop("disabled", PropType.Bool, false, "Disables input.")) with
        {
            A11y = ImmutableArray.Create(LabelledField("TextArea")),
        },
        Kind(NodeKind.Checkbox, "input", "checkbox", "checkbox", ChildPolicy.Inline, true,
            FOCUS_EVENTS.AddRange(new[] { "change" }),
            Prop("checked", PropType.Bool, false, "Checked state."),
            Prop("labelledBy", PropType.String, false, "Id of the visible Text naming the checkbox."),
            Prop("disabled", PropType.Bool, false, "Disables input.")) with
        {
            WebElement = "input[type=checkbox]",
            A11y = ImmutableArray.Create(new A11yRequirement(
                "field-label",
                "A Checkbox needs a label that names what it toggles.",
                A11ySatisfaction.AnyPropOrTextContent,
                ImmutableArray.Create("label", "labelledBy"),
                "give the Checkbox text content, a `label`, or `labelledBy`")),
        },
        Kind(NodeKind.Select, "select", "combobox", "comboBox", ChildPolicy.None, true,
            FOCUS_EVENTS.AddRange(new[] { "change" }),
            Prop("value", PropType.String, false, "Selected option value."),
            Prop("labelledBy", PropType.String, false, "Id of the visible Text naming the field."),
            Prop("disabled", PropType.Bool, false, "Disables input.")) with
        {
            A11y = ImmutableArray.Create(LabelledField("Select")),
        },
        Kind(NodeKind.List, "ul", "list", "list", ChildPolicy.ListItemsOnly, false, NO_EVENTS,
            Prop("ordered", PropType.Bool, false, "Ordered list (ol) instead of ul.")),
        Kind(NodeKind.ListItem, "li", "listitem", "listItem", ChildPolicy.Any, false, POINTER_EVENTS),
        Kind(NodeKind.Spacer, "div", "none", "none", ChildPolicy.None, false, NO_EVENTS) with
        {
            AriaRoleIsImplicit = false,
        },
        Kind(NodeKind.Divider, "hr", "separator", "separator", ChildPolicy.None, false, NO_EVENTS),
        // The web view (docs/webview.md): optional, the lilyframe_webview package; a host without it reports the command
        // that adds it. Its methods (reload, back, forward, executeScript, postMessage) act on the node by its id.
        Kind(NodeKind.WebView, "iframe", null, "webView", ChildPolicy.None, true,
            FOCUS_EVENTS.AddRange(new[] { "navigated", "titleChanged", "message" }),
            Prop("src", PropType.String, false, "The page: a web address, or a page of the site."),
            Prop("html", PropType.String, false, "The page given as HTML text (the iframe's srcdoc); it wins over src."),
            Prop("title", PropType.String, false, "What it shows: its accessible name (the iframe's title)."),
            Prop("keepAlive", PropType.Bool, false, "Never suspended nor unloaded while hidden (a call, music)."),
            Prop("suspendAfter", PropType.Number, false, "Seconds hidden before it sleeps (5 by default; negative: never)."),
            Prop("unloadAfter", PropType.Number, false,
                "Seconds hidden before it is unloaded, its last picture kept (60 by default; negative: never).")) with
        {
            A11y = ImmutableArray.Create(new A11yRequirement(
                "frame-title",
                "A WebView needs a title that says what it shows.",
                A11ySatisfaction.AnyProp,
                ImmutableArray.Create("title", "label"),
                "add `title: \"what the page is\"`")),
        });

    private static readonly ImmutableDictionary<NodeKind, NodeKindInfo> BY_KIND =
        ALL.ToImmutableDictionary(info => info.Kind);

    public static ImmutableArray<NodeKindInfo> All => ALL;

    public static NodeKindInfo Get(NodeKind kind) => BY_KIND[kind];

    public static bool TryParse(string name, out NodeKind kind) =>
        Enum.TryParse(name, ignoreCase: false, out kind) && Enum.IsDefined(kind);

    private static PropSpec Prop(string name, PropType type, bool required, string description) =>
        new PropSpec(name, type, required, description);

    private static NodeKindInfo Kind(
        NodeKind kind,
        string element,
        string? ariaRole,
        string nativeRole,
        ChildPolicy children,
        bool focusable,
        ImmutableArray<string> events,
        params PropSpec[] props) =>
        new NodeKindInfo(kind, element, ariaRole, nativeRole, children, focusable,
            CommonProps.AddRange(props), ImmutableArray<A11yRequirement>.Empty, events);
}
