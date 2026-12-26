// SPDX-License-Identifier: MIT

#include "ArchVizViewerSwitches.h"

#include "ArchVizViewerLights.h"
#include "Components/LightComponent.h"

namespace ArchViz
{
	namespace
	{
		/** An element's id follows these. */
		const TCHAR* const DoorSwitch = TEXT("door:");
		const TCHAR* const LightSwitch = TEXT("lights:");

		/** A light recessed in a surface may be this far above its face. */
		constexpr double Slack = 1;

		bool Covers(const TArray<FVector2D>& Outline, const FVector& At)
		{
			bool bInside = false;
			for (int32 I = 0, J = Outline.Num() - 1; I < Outline.Num(); J = I++)
			{
				const FVector2D A = Outline[I], B = Outline[J];
				if ((A.Y > At.Y) != (B.Y > At.Y) && At.X < A.X + (At.Y - A.Y) * (B.X - A.X) / (B.Y - A.Y))
				{
					bInside = !bInside;
				}
			}
			return bInside;
		}

		/** The lowest element of the kind over the point, or null. */
		const FElement* Over(const FScene& Scene, const TCHAR* Kind, const FVector& At)
		{
			const FElement* Out = nullptr;
			double Lowest = TNumericLimits<double>::Max();
			for (const FElement& Element : Scene.Elements)
			{
				if (Element.Kind != Kind)
				{
					continue;
				}
				for (const FPrism& Prism : Element.Collision)
				{
					// A sloped roof's solid reaches from its eave to its ridge, so
					// a fixture under it may be above its lowest point.
					const double Face = Element.Kind == TEXT("roof") ? Prism.ZMax : Prism.ZMin;
					if (Face >= At.Z - Slack && Prism.ZMin < Lowest && Covers(Prism.Outline, At))
					{
						Lowest = Prism.ZMin;
						Out = &Element;
					}
				}
			}
			return Out;
		}

		bool AnyOn(const FLoadResult& Loaded, const TArray<FString>& Fixtures)
		{
			return Fixtures.ContainsByPredicate([&](const FString& Id) {
				const ULightComponent* Light = Loaded.Lights.FindRef(Id);
				return Light && Light->GetVisibleFlag();
			});
		}
	}

	TMap<FString, TArray<FString>> CeilingSwitches(const FScene& Scene)
	{
		TSet<FString> Fixtures;
		for (const FElement& Element : Scene.Elements)
		{
			if (Element.bFixture)
			{
				Fixtures.Add(Element.Id);
			}
		}
		TMap<FString, TArray<FString>> Out;
		for (const FLight& Light : Scene.Lights)
		{
			if (!Fixtures.Contains(Light.Id))
			{
				continue;
			}
			const FElement* Surface = Over(Scene, TEXT("ceiling"), Light.Position);
			if (!Surface)
			{
				Surface = Over(Scene, TEXT("roof"), Light.Position);
			}
			if (Surface)
			{
				Out.FindOrAdd(Surface->Id).Add(Light.Id);
			}
		}
		for (const FVariantSlot& Slot : Scene.VariantSlots)
		{
			for (const FString& Id : Slot.Reach)
			{
				Out.Remove(Id);
			}
		}
		return Out;
	}

	void AddSwitches(const FLoadResult& Loaded, const TMap<FString, TArray<FString>>& Ceilings,
		const FString& ElementId, TArray<FString>& Out)
	{
		if (Loaded.Doors.Contains(ElementId))
		{
			Out.Add(DoorSwitch + ElementId);
		}
		if (Ceilings.Contains(ElementId))
		{
			Out.Add(LightSwitch + ElementId);
		}
	}

	bool IsSwitch(const FString& SlotId)
	{
		return SlotId.StartsWith(DoorSwitch) || SlotId.StartsWith(LightSwitch);
	}

	FPrompt SwitchPrompt(const FLoadResult& Loaded, const TMap<FString, TArray<FString>>& Ceilings,
		const FString& SlotId)
	{
		FPrompt Out;
		FString Id = SlotId;
		if (Id.RemoveFromStart(DoorSwitch))
		{
			if (const FPlacedDoor* Door = Loaded.Doors.Find(Id))
			{
				Out.Label = TEXT("Door");
				Out.Value = Door->bOpen ? TEXT("open") : TEXT("closed");
			}
		}
		else if (Id.RemoveFromStart(LightSwitch))
		{
			if (const TArray<FString>* Fixtures = Ceilings.Find(Id))
			{
				Out.Label = TEXT("Lights");
				Out.Value = AnyOn(Loaded, *Fixtures) ? TEXT("on") : TEXT("off");
			}
		}
		return Out;
	}

	bool Flip(FLoadResult& Loaded, const TMap<FString, TArray<FString>>& Ceilings, const FString& SlotId)
	{
		FString Id = SlotId;
		if (Id.RemoveFromStart(DoorSwitch))
		{
			FPlacedDoor* Door = Loaded.Doors.Find(Id);
			if (Door)
			{
				Door->bOpen = !Door->bOpen;
			}
			return Door != nullptr;
		}
		const TArray<FString>* Fixtures = Id.RemoveFromStart(LightSwitch) ? Ceilings.Find(Id) : nullptr;
		if (!Fixtures)
		{
			return false;
		}
		const bool bOn = !AnyOn(Loaded, *Fixtures);
		for (const FString& Fixture : *Fixtures)
		{
			if (const ULightComponent* Light = Loaded.Lights.FindRef(Fixture))
			{
				SetLight(Loaded, Fixture, Light->Intensity, Light->Temperature, bOn);
			}
		}
		return true;
	}
}
