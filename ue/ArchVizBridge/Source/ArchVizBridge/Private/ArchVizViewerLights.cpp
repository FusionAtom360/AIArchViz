// SPDX-License-Identifier: MIT

#include "ArchVizViewerLights.h"

#include "Components/LightComponent.h"

namespace ArchViz
{
	namespace
	{
		const FLightingPreset* FindPreset(const FScene& Scene, const FString& Id)
		{
			return Scene.LightingPresets.FindByPredicate([&](const FLightingPreset& P) { return P.Id == Id; });
		}

		/** The kelvin a color temperature slot of the fixture holds, or `Own`. */
		double Chosen(const FScene& Scene, const FString& Fixture, double Own)
		{
			for (const FVariantSlot& Slot : Scene.VariantSlots)
			{
				if (Slot.Kind == TEXT("color_temperature") && Slot.Owner == Fixture)
				{
					return Slot.Kelvins.FindRef(Slot.Selected);
				}
			}
			return Own;
		}
	}

	void SetLight(const FLoadResult& Loaded, const FString& Fixture, double Lumens, double Kelvin, bool bOn)
	{
		const double Shown = Chosen(Loaded.Scene, Fixture, Kelvin);
		if (ULightComponent* Light = Loaded.Lights.FindRef(Fixture))
		{
			Light->SetIntensity(static_cast<float>(Lumens));
			Light->SetTemperature(static_cast<float>(Shown));
			Light->SetVisibility(bOn);
		}
		if (const FGlow* Glow = Loaded.Glows.Find(Fixture))
		{
			SetGlow(*Glow, Lumens, Shown, bOn);
		}
	}

	void ShowLighting(const FLoadResult& Loaded, const FVariantSlot& Slot)
	{
		for (const FString& Option : Slot.Options)
		{
			const FLightingPreset* Preset = FindPreset(Loaded.Scene, Option);
			for (int32 I = 0; Preset && I < Preset->Entries.Num(); ++I)
			{
				const FLight* Own = Loaded.Scene.Lights.FindByPredicate(
					[&](const FLight& L) { return L.Id == Preset->Entries[I].Fixture; });
				if (Own)
				{
					SetLight(Loaded, Own->Id, Own->Lumens, Own->Kelvin, true);
				}
			}
		}
		if (const FLightingPreset* Selected = FindPreset(Loaded.Scene, Slot.Selected))
		{
			for (const FLightingEntry& Entry : Selected->Entries)
			{
				SetLight(Loaded, Entry.Fixture, Entry.Lumens, Entry.Kelvin, Entry.bOn);
			}
		}
	}

	void ShowColorTemperature(const FLoadResult& Loaded, const FString& Fixture)
	{
		if (const ULightComponent* Light = Loaded.Lights.FindRef(Fixture))
		{
			// The kelvin passed is replaced by the slot's.
			SetLight(Loaded, Fixture, Light->Intensity, Light->Temperature, Light->GetVisibleFlag());
		}
	}

	int32 SpreadColorTemperature(FLoadResult& Loaded, int32 SlotIndex, bool bOnlyThis)
	{
		const FVariantSlot From = Loaded.Scene.VariantSlots[SlotIndex];
		const int32 Kelvin = From.Kelvins.FindRef(From.Selected);
		int32 Count = 1;
		ShowColorTemperature(Loaded, From.Owner);
		for (FVariantSlot& Slot : Loaded.Scene.VariantSlots)
		{
			if (bOnlyThis || Slot.Kind != TEXT("color_temperature") || Slot.Id == From.Id ||
				!From.Group.Contains(Slot.Owner))
			{
				continue;
			}
			if (const FString* Option = Slot.Kelvins.FindKey(Kelvin))
			{
				Slot.Selected = *Option;
				ShowColorTemperature(Loaded, Slot.Owner);
				++Count;
			}
		}
		return Count;
	}
}
