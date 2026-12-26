// SPDX-License-Identifier: MIT
// What E changes that scene.json has no slot for, so nothing is written and a
// reload forgets it: a door (T-626) and the lights of a ceiling (T-625).

#pragma once

#include "ArchVizOverlay.h"
#include "ArchVizSceneLoader.h"
#include "CoreMinimal.h"

namespace ArchViz
{
	/**
	 * The fixtures each ceiling switches, by element id: the catalog fixtures
	 * that hang from it, which is the lowest ceiling over the light or, with
	 * none, the lowest roof. A ceiling with a lighting slot has its presets
	 * instead, and is not listed.
	 */
	TMap<FString, TArray<FString>> CeilingSwitches(const FScene& Scene);

	/** Adds the element's own switches, which come before its slots. */
	void AddSwitches(const FLoadResult& Loaded, const TMap<FString, TArray<FString>>& Ceilings,
		const FString& ElementId, TArray<FString>& Out);

	/** Whether the id is a switch and not a slot of scene.json. */
	bool IsSwitch(const FString& SlotId);

	/** What E would change, and its value now. */
	FPrompt SwitchPrompt(const FLoadResult& Loaded, const TMap<FString, TArray<FString>>& Ceilings,
		const FString& SlotId);

	/** Opens or closes, on or off; false when the scene has no such switch. */
	bool Flip(FLoadResult& Loaded, const TMap<FString, TArray<FString>>& Ceilings, const FString& SlotId);
}
