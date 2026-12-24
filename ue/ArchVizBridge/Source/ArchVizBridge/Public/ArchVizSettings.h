// SPDX-License-Identifier: MIT
// What the Esc menu shows that is kept over a restart or read from a file
// (T-601).

#pragma once

#include "CoreMinimal.h"

namespace ArchViz
{
	/** How much the view turns for the mouse, 1 as built. */
	ARCHVIZBRIDGE_API float Sensitivity();
	ARCHVIZBRIDGE_API void SetSensitivity(float Value);
	/** Writes it to the settings file, where a restart finds it. */
	ARCHVIZBRIDGE_API void SaveSensitivity();

	/** The sensitivity at a place on the slider, 0 to 1: 0.2 to 5, 1 in the middle. */
	ARCHVIZBRIDGE_API float SensitivityAt(float Slider);
	ARCHVIZBRIDGE_API float SliderAt(float Sensitivity);

	/** "Dec 22, 2026, 11:52 am", in the computer's time zone. */
	ARCHVIZBRIDGE_API FString WrittenText(const FDateTime& Utc);
}
