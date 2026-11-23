namespace LilyFrame.Model.Nodes;

/// <summary>
/// The closed set of node kinds of LilyFrame 0.1. A kind fixes the semantic element on the web and the native role,
/// so an author never chooses a tag. Adding a kind is a specification change (docs/spec.md §3.1).
/// </summary>
public enum NodeKind
{
    Box,
    Row,
    Column,
    Stack,
    Text,
    Heading,
    Paragraph,
    Link,
    Image,
    Button,
    Input,
    TextArea,
    Checkbox,
    Select,
    List,
    ListItem,
    Spacer,
    Divider,

    /// <summary>
    /// The platform's web view (the optional lilyframe_webview package): a full browser in a box, for a page LilyFrame
    /// does not render itself. An iframe on the web; natively the platform's view off screen, drawn as a texture.
    /// </summary>
    WebView,
}
