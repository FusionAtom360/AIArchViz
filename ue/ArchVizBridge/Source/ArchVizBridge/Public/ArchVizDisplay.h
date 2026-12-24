// SPDX-License-Identifier: MIT
// The picture and window settings of the menu's Display tab (T-602, mockup
// 26). All are kept over a restart: the field of view in the plugin's own
// section of the settings file, the rest by the engine's UGameUserSettings.
// Each applies as it is set; SaveDisplay writes them.

#pragma once

#include "CoreMinimal.h"

namespace ArchViz
{
	/** Unreal's levels: 1 Medium, 2 High, 3 Epic (the default), 4 Cinematic. */
	ARCHVIZBRIDGE_API int32 Quality();
	/** Sets every scalability group; the render scale stays. */
	ARCHVIZBRIDGE_API void SetQuality(int32 Level);

	/** Percent of the window's pixels the scene is drawn at, as drawn now. */
	ARCHVIZBRIDGE_API float RenderScale();
	/** 50 to 100; 0 leaves it to the engine, as by default. */
	ARCHVIZBRIDGE_API void SetRenderScale(float Percent);

	/** Degrees across, 90 by default. */
	ARCHVIZBRIDGE_API float FieldOfView();
	ARCHVIZBRIDGE_API void SetFieldOfView(float Degrees);

	ARCHVIZBRIDGE_API bool FullScreen();
	ARCHVIZBRIDGE_API void SetFullScreen(bool bFull);

	ARCHVIZBRIDGE_API bool VSync();
	ARCHVIZBRIDGE_API void SetVSync(bool bOn);

	/** The host as it is without settings: Epic, the engine's render scale, 90, full screen, no V-Sync. */
	ARCHVIZBRIDGE_API void DefaultDisplay();

	ARCHVIZBRIDGE_API void SaveDisplay();

	/** "25 ms, 40 frames a second". */
	ARCHVIZBRIDGE_API FString FrameText(double Seconds);

	constexpr float LeastRenderScale = 50;
	constexpr float LeastFieldOfView = 60;
	constexpr float MostFieldOfView = 120;
}
