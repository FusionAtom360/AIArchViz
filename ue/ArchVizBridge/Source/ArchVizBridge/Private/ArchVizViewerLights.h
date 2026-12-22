// SPDX-License-Identifier: MIT
// What the viewer does to a loaded scene's lights: lighting presets (Q-147)
// and color temperature slots (DEC-85).

#pragma once

#include "ArchVizSceneLoader.h"
#include "CoreMinimal.h"

namespace ArchViz
{
	/**
	 * Sets a fixture's light and glow. A color temperature slot of the fixture
	 * overrides `Kelvin`.
	 */
	void SetLight(const FLoadResult& Loaded, const FString& Fixture, double Lumens, double Kelvin, bool bOn);

	/**
	 * Sets the lights of the selected preset. Every light any option of the
	 * slot sets first goes back to its own values from scene.json, so a light
	 * the selected preset does not list shows those (Q-147).
	 */
	void ShowLighting(const FLoadResult& Loaded, const FVariantSlot& Slot);

	/** Shows a color temperature slot's selection, leaving the lumens and on/off. */
	void ShowColorTemperature(const FLoadResult& Loaded, const FString& Fixture);

	/**
	 * Gives the value the slot `SlotIndex` now holds to the slots of its group,
	 * unless `bOnlyThis`, and shows them. A slot that does not offer the value
	 * is left. Returns how many lights were given it.
	 */
	int32 SpreadColorTemperature(FLoadResult& Loaded, int32 SlotIndex, bool bOnlyThis);
}
