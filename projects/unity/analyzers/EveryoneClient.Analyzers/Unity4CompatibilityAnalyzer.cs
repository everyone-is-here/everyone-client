using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace EveryoneClient.Analyzers;

[DiagnosticAnalyzer(LanguageNames.CSharp)]
public sealed class Unity4CompatibilityAnalyzer : DiagnosticAnalyzer
{
    private const string DiagnosticId = "EVC0001";

    private static readonly ImmutableDictionary<string, string> ForbiddenMembers =
        ImmutableDictionary<string, string>.Empty.Add(
            "isActiveAndEnabled",
            "enabled with gameObject.activeInHierarchy");

    private static readonly DiagnosticDescriptor Rule = new(
        DiagnosticId,
        "Unity API is unavailable in Unity 4",
        "Unity member '{0}' is not available in Unity 4; use {1} instead",
        "Compatibility",
        DiagnosticSeverity.Warning,
        isEnabledByDefault: true);

    public override ImmutableArray<DiagnosticDescriptor> SupportedDiagnostics =>
        ImmutableArray.Create(Rule);

    public override void Initialize(AnalysisContext context)
    {
        context.ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None);
        context.EnableConcurrentExecution();
        context.RegisterSyntaxNodeAction(
            AnalyzeMemberAccess,
            SyntaxKind.SimpleMemberAccessExpression);
    }

    private static void AnalyzeMemberAccess(SyntaxNodeAnalysisContext context)
    {
        var access = (MemberAccessExpressionSyntax)context.Node;
        var name = access.Name.Identifier.ValueText;
        if (!ForbiddenMembers.TryGetValue(name, out var replacement))
        {
            return;
        }

        var symbol = context.SemanticModel.GetSymbolInfo(access, context.CancellationToken).Symbol;
        if (symbol == null || !IsUnityType(symbol.ContainingType))
        {
            return;
        }

        context.ReportDiagnostic(Diagnostic.Create(Rule, access.GetLocation(), name, replacement));
    }

    private static bool IsUnityType(INamedTypeSymbol? type)
    {
        for (var current = type; current != null; current = current.BaseType)
        {
            if (current.ContainingNamespace.ToDisplayString().StartsWith("UnityEngine"))
            {
                return true;
            }
        }

        return false;
    }
}
