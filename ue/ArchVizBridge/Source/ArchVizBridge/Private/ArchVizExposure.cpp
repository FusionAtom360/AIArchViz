// SPDX-License-Identifier: MIT
// How the viewer exposes the picture (T-581, DEC-100): daylight and the lamps
// are both in physical units, so what is outdoors is some hundred times as
// bright as a lamp-lit room.

#include "ArchVizViewer.h"

#include "Engine/PostProcessVolume.h"
#include "Engine/World.h"

void AArchVizViewer::EnsureExposure()
{
	APostProcessVolume* Volume = Cast<APostProcessVolume>(Exposure);
	if (!Volume)
	{
		Volume = GetWorld()->SpawnActor<APostProcessVolume>();
		Volume->bUnbound = true;
		FPostProcessSettings& Settings = Volume->Settings;
		// The engine meters up to 16 candelas per square meter and exposes
		// for no more, which a few fixtures pass and daylight passes a
		// thousandfold: all of it drew white. Both ceilings are raised.
		Settings.bOverride_HistogramLogMax = true;
		Settings.HistogramLogMax = 20;
		Settings.bOverride_AutoExposureMaxBrightness = true;
		Settings.AutoExposureMaxBrightness = 100000;
		// A room with nothing to light it stays dark: without a floor the
		// exposure opens until twilight reads as day.
		Settings.bOverride_AutoExposureMinBrightness = true;
		Settings.AutoExposureMinBrightness = 1;
		// The exposure follows the middle of the screen's tones, not the
		// brightest, so a window or a sunlit patch coming into view hardly
		// changes it.
		Settings.bOverride_AutoExposureLowPercent = true;
		Settings.AutoExposureLowPercent = 40;
		Settings.bOverride_AutoExposureHighPercent = true;
		Settings.AutoExposureHighPercent = 70;
		Settings.bOverride_AutoExposureBias = true;
		Settings.AutoExposureBias = 0;
		// Stops a second: walking in from the sun is not a wait in the dark.
		Settings.bOverride_AutoExposureSpeedUp = true;
		Settings.AutoExposureSpeedUp = 6;
		Settings.bOverride_AutoExposureSpeedDown = true;
		Settings.AutoExposureSpeedDown = 4;
		// What is far brighter or darker than the rest is drawn nearer to it,
		// so both sides of a window are seen.
		Settings.bOverride_LocalExposureHighlightContrastScale = true;
		Settings.LocalExposureHighlightContrastScale = 0.5f;
		Settings.bOverride_LocalExposureShadowContrastScale = true;
		Settings.LocalExposureShadowContrastScale = 0.4f;
		Exposure = Volume;
	}
	// A trace of the screen finds a lit lens or tube in view and lights the
	// room with it a second time, by an amount that changes with where one
	// looks. Rooms without fixtures keep the engine's traces.
	Volume->Settings.bOverride_LumenFinalGatherScreenTraces = !Result.Glows.IsEmpty();
	Volume->Settings.LumenFinalGatherScreenTraces = false;
}
