// SPDX-License-Identifier: MIT
// The Proposed list (spec 12.4), line by line and by subject (T-601).

#include "ArchVizScenePackage.h"

namespace ArchViz
{
	TArray<FProposedLine> ProposedLines(const FScene& Scene)
	{
		TArray<FProposedLine> Out;
		for (const FProposed& Item : Scene.Proposed)
		{
			// "/clearance/back" is "clearance back", of the kind "clearance".
			const FString Path = Item.Field.RightChop(1).Replace(TEXT("_"), TEXT(" "));
			FString Kind = Path, Rest;
			Path.Split(TEXT("/"), &Kind, &Rest);
			Out.Add({ Item.Subject, Kind, Path.Replace(TEXT("/"), TEXT(" ")),
				Item.Display.IsEmpty() ? FString(TEXT("not set")) : Item.Display });
		}
		const auto Name = [](const FElement& Element) -> FString {
			return Element.Label.IsEmpty() ? Element.Id : Element.Title();
		};
		for (const FElement& Element : Scene.Elements)
		{
			if (Element.bGenerated)
			{
				Out.Add({ Name(Element), TEXT("model"), TEXT("model"), TEXT("Generated") });
			}
		}
		for (const FMaterial& Material : Scene.Materials)
		{
			if (Material.Fidelity == TEXT("generated"))
			{
				Out.Add({ Material.Name, TEXT("material"), TEXT("material"), TEXT("Generated") });
			}
		}
		for (const FLight& Light : Scene.Lights)
		{
			if (!Light.bIes || Light.bIesApplied)
			{
				continue;
			}
			const FElement* Fixture = Scene.Elements.FindByPredicate(
				[&](const FElement& Element) { return Element.Id == Light.Id; });
			Out.Add({ Fixture ? Name(*Fixture) : Light.Id, TEXT("IES profile"), TEXT("IES profile"),
				TEXT("not applied") });
		}
		return Out;
	}

	FString ProposedText(const FProposedLine& Line)
	{
		return FString::Printf(TEXT("%s %s: %s"), *Line.Subject, *Line.What, *Line.Value);
	}

	TArray<FString> ProposedList(const FScene& Scene)
	{
		TArray<FString> Out;
		for (const FProposedLine& Line : ProposedLines(Scene))
		{
			Out.Add(ProposedText(Line));
		}
		return Out;
	}

	TArray<FProposedGroup> ProposedGroups(const TArray<FProposedLine>& Lines)
	{
		TArray<FProposedGroup> Out;
		TArray<TArray<FString>> Kinds;
		for (const FProposedLine& Line : Lines)
		{
			int32 At = Out.IndexOfByPredicate([&](const FProposedGroup& G) {
				return G.Subject.Equals(Line.Subject, ESearchCase::CaseSensitive);
			});
			if (At == INDEX_NONE)
			{
				At = Out.Add({ Line.Subject, FString(), {} });
				Kinds.AddDefaulted();
			}
			Out[At].Lines.Add(Line);
			Kinds[At].AddUnique(Line.Kind);
		}
		for (int32 I = 0; I < Out.Num(); ++I)
		{
			Out[I].Kinds = FString::Join(Kinds[I], TEXT(", "));
		}
		return Out;
	}
}
