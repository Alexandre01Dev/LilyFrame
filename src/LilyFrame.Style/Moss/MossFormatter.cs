using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss.Syntax;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Moss;

/// <summary>Canonical formatter for valid .moss syntax. Comments and blank lines are retained.</summary>
public static class MossFormatter
{
    /// <summary>Formats source text. Invalid input is returned unchanged so recovery never drops user text.</summary>
    public static string Format(string text)
    {
        ArgumentNullException.ThrowIfNull(text);
        SourceText source = new SourceText(text);
        DiagnosticBag diagnostics = new DiagnosticBag(source);
        MossFile file = MossParser.Parse(source, diagnostics);
        return diagnostics.HasErrors ? text : Format(file);
    }

    /// <summary>Formats a parsed file into stable four-space-indented source with a final newline.</summary>
    public static string Format(MossFile file)
    {
        ArgumentNullException.ThrowIfNull(file);
        Writer writer = new Writer();
        foreach (ItemNode item in file.Items)
        {
            writer.Leading(item.Leading, 0);
            writer.Item(item);
        }

        writer.Leading(file.TrailingComments, 0);
        return writer.Finish();
    }

    private sealed class Writer
    {
        private readonly List<string> _lines = new List<string>();

        public void Item(ItemNode item)
        {
            switch (item)
            {
                case TokensNode tokens:
                    OpenBlock(tokens.Theme is null ? "tokens" : "tokens @" + tokens.Theme, tokens.Body, 0);
                    break;
                case PageNode page:
                    OpenBlock("page", page.Body, 0);
                    break;
                case PageResetNode reset:
                    _lines.Add("page " + reset.Mode);
                    break;
                case BreakpointsNode breakpoints:
                    OpenBlock("breakpoints", breakpoints.Body, 0);
                    break;
                case StyleNode style:
                    string extends = style.Extends is null ? "" : " extends " + style.Extends;
                    OpenBlock("style " + style.Name + extends, style.Body, 0);
                    break;
                case KeyframesNode keyframes:
                    Keyframes(keyframes);
                    break;
            }

            Trailing(item.TrailingComment);
        }

        public void Leading(MossTrivia trivia, int indent)
        {
            if (trivia.BlankLineBefore && _lines.Count > 0 && _lines[^1].Length > 0)
            {
                _lines.Add("");
            }

            foreach (string comment in trivia.Comments)
            {
                _lines.Add(Indent(indent) + comment.Trim());
            }
        }

        public string Finish()
        {
            while (_lines.Count > 0 && _lines[^1].Length == 0)
            {
                _lines.RemoveAt(_lines.Count - 1);
            }

            return _lines.Count == 0 ? "" : string.Join("\n", _lines) + "\n";
        }

        private void OpenBlock(string header, BlockNode block, int indent)
        {
            _lines.Add(Indent(indent) + header + " {");
            foreach (MemberNode member in block.Members)
            {
                Leading(member.Leading, indent + 1);
                Member(member, indent + 1);
            }

            Leading(block.DanglingComments, indent + 1);
            _lines.Add(Indent(indent) + "}");
        }

        private void Member(MemberNode member, int indent)
        {
            switch (member)
            {
                case DeclarationNode declaration:
                    _lines.Add(Indent(indent) + declaration.Name + ": " +
                        (declaration.Value is null ? "" : Value(declaration.Value)) + ";");
                    break;
                case StateBlockNode state:
                    OpenBlock(":" + state.State, state.Body, indent);
                    break;
                case BreakpointBlockNode breakpoint:
                    OpenBlock("@" + breakpoint.Breakpoint, breakpoint.Body, indent);
                    break;
                case VariantNode variant:
                    string options = variant.IsChoice
                        ? ": " + string.Join(" | ",
                            variant.Options.Select(option => (option.IsDefault ? "default " : "") + option.Name))
                        : "";
                    OpenBlock("variant " + variant.Name + options, variant.Body, indent);
                    break;
                case VariantOptionBlockNode option:
                    OpenBlock(option.Option, option.Body, indent);
                    break;
                case WhenNode combination:
                    OpenBlock("when " + string.Join(" and ", combination.Terms.Select(Term)
                        .Concat(combination.Ancestors.Select(Ancestor))), combination.Body, indent);
                    break;
                case AttributeBlockNode attribute:
                    OpenBlock(Attribute(attribute.Name, attribute.Value), attribute.Body, indent);
                    break;
                case ElementBlockNode element:
                    OpenBlock("::" + element.Element, element.Body, indent);
                    break;
                case PageRuleNode rule:
                    OpenBlock(string.Join(", ", rule.Selectors), rule.Body, indent);
                    break;
                case KeyframeNode frame:
                    string selector = string.Join(", ", frame.Selectors.Select(Value));
                    OpenBlock(selector, frame.Body, indent);
                    break;
            }

            Trailing(member.TrailingComment);
        }

        private void Keyframes(KeyframesNode node)
        {
            _lines.Add("@keyframes " + node.Name + " {");
            foreach (KeyframeNode frame in node.Frames)
            {
                Leading(frame.Leading, 1);
                Member(frame, 1);
            }

            Leading(node.DanglingComments, 1);
            _lines.Add("}");
        }

        private void Trailing(string? comment)
        {
            if (comment is null || _lines.Count == 0)
            {
                return;
            }

            _lines[^1] += " " + comment.Trim();
        }

        private static string Term(WhenTermSyntax term) =>
            (term.Negated ? "not " : "") + (term.Option is null ? term.Variant : term.Variant + "." + term.Option);

        private static string Attribute(string name, string? value) =>
            value is null ? "[" + name + "]" : "[" + name + "=\"" + Escape(value) + "\"]";

        private static string Ancestor(WhenAncestorSyntax ancestor) =>
            "in " + ancestor.Style
            + (ancestor.Terms.IsEmpty ? "" : "(" + string.Join(" and ", ancestor.Terms.Select(Term)) + ")")
            + (ancestor.State is null ? "" : ":" + ancestor.State)
            + (ancestor.AttributeName is null ? "" : Attribute(ancestor.AttributeName, ancestor.AttributeValue));

        private static string Value(ValueListNode value) => string.Join(", ", value.Items.Select(Sequence));

        private static string Sequence(ValueSequenceNode sequence) =>
            string.Join(" ", sequence.Components.Select(Value));

        private static string Value(ValueNode value) => value switch
        {
            NumberNode number => CssNumber.Format(number.Value) + number.Unit,
            HexColorNode hex => hex.Text.ToLowerInvariant(),
            StringNode text => "\"" + Escape(text.Value) + "\"",
            IdentifierNode identifier => identifier.Name,
            FunctionNode function => function.Name + "(" + Value(function.Arguments) + ")",
            ParenthesizedNode parenthesized => "(" + Value(parenthesized.Inner) + ")",
            NegateNode negate => "-" + Value(negate.Operand),
            BinaryNode binary => Value(binary.Left) + " " + Operator(binary.Operator) + " " + Value(binary.Right),
            _ => throw new InvalidOperationException($"Unknown value node {value.GetType().Name}.")
        };

        private static string Operator(BinaryOperator op) => op switch
        {
            BinaryOperator.Add => "+",
            BinaryOperator.Subtract => "-",
            BinaryOperator.Multiply => "*",
            _ => "/",
        };

        private static string Escape(string value) => value.Replace("\\", "\\\\", StringComparison.Ordinal)
            .Replace("\"", "\\\"", StringComparison.Ordinal);

        private static string Indent(int level) => new string(' ', level * 4);
    }
}
