using System.Collections.Immutable;

namespace LillyFrame.Model.Nodes;

/// <summary>A requirement a node does not meet.</summary>
public sealed record A11yViolation(Node Node, A11yRequirement Requirement);

/// <summary>
/// Evaluates the data-declared <see cref="A11yRequirement"/>s of a tree. Pure; the LF7xxx analyzers (L16) turn
/// violations into diagnostics with source locations.
/// </summary>
public static class A11yEvaluator
{
    public static bool IsSatisfied(Node node, A11yRequirement requirement)
    {
        ArgumentNullException.ThrowIfNull(node);
        ArgumentNullException.ThrowIfNull(requirement);
        if (node.GetProp("hidden") is BoolProp { Value: true })
        {
            return true;
        }

        foreach (string prop in requirement.Props)
        {
            PropValue? value = node.GetProp(prop);
            bool present = value switch
            {
                StringProp s => !string.IsNullOrWhiteSpace(s.Value),
                BoolProp b => b.Value,
                NumberProp => true,
                _ => false,
            };
            if (present)
            {
                return true;
            }
        }

        return requirement.Satisfaction == A11ySatisfaction.AnyPropOrTextContent
            && !string.IsNullOrWhiteSpace(node.TextContent());
    }

    public static ImmutableArray<A11yViolation> Evaluate(Node root)
    {
        ArgumentNullException.ThrowIfNull(root);
        ImmutableArray<A11yViolation>.Builder violations = ImmutableArray.CreateBuilder<A11yViolation>();
        Visit(root, violations);
        return violations.ToImmutable();
    }

    private static void Visit(Node node, ImmutableArray<A11yViolation>.Builder violations)
    {
        if (node.GetProp("hidden") is BoolProp { Value: true })
        {
            return;
        }

        foreach (A11yRequirement requirement in node.Info.A11y)
        {
            if (!IsSatisfied(node, requirement))
            {
                violations.Add(new A11yViolation(node, requirement));
            }
        }

        foreach (Node child in node.Children)
        {
            Visit(child, violations);
        }
    }
}
