// SPDX-License-Identifier: MIT

#include "ArchVizDisplay.h"

#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "GameFramework/GameUserSettings.h"
#include "LegacyScreenPercentageDriver.h"
#include "Misc/ConfigCacheIni.h"
#include "Scalability.h"
#include "UnrealClient.h"
#include "UnrealEngine.h"

namespace
{
	const TCHAR* DisplaySection = TEXT("ArchViz");
	const TCHAR* FieldKey = TEXT("FieldOfView");
	constexpr float DefaultFieldOfView = 90;
	constexpr int32 Medium = 1;
	constexpr int32 Epic = 3;
	constexpr int32 Cinematic = 4;
	/** The size of the window that "Window" opens. */
	const FIntPoint WindowSize(1280, 720);

	UGameUserSettings& Settings()
	{
		UGameUserSettings& Out = *GEngine->GetGameUserSettings();
		// Settings never saved are reset by the first use of them; that has to
		// happen before a change, not after it.
		Out.ValidateSettings();
		return Out;
	}

	/** Puts all but the window's size and mode to work. */
	void Apply()
	{
		Settings().ApplyNonResolutionSettings();
	}
}

namespace ArchViz
{
	int32 Quality()
	{
		return Scalability::GetQualityLevels().GlobalIlluminationQuality;
	}

	void SetQuality(int32 Level)
	{
		const float Scale = Scalability::GetQualityLevels().ResolutionQuality;
		Settings().SetOverallScalabilityLevel(FMath::Clamp(Level, Medium, Cinematic));
		// The level brings a render scale of its own; the viewer's stays.
		Settings().ScalabilityQuality.ResolutionQuality = Scale;
		Apply();
	}

	float RenderScale()
	{
		const float Set = Scalability::GetQualityLevels().ResolutionQuality;
		if (Set > 0)
		{
			return Set;
		}
		// Left to the engine, it follows the window's pixels.
		FVector2D Size(1920, 1080);
		if (GEngine && GEngine->GameViewport)
		{
			GEngine->GameViewport->GetViewportSize(Size);
		}
		FStaticResolutionFractionHeuristic Heuristic;
		Heuristic.Settings.PullRunTimeRenderingSettings(EViewStatusForScreenPercentage::Desktop);
		Heuristic.TotalDisplayedPixelCount = FMath::Max(1, static_cast<int32>(Size.X * Size.Y));
		Heuristic.DPIScale = 1;
		return 100 * Heuristic.ResolveResolutionFraction();
	}

	void SetRenderScale(float Percent)
	{
		Settings().ScalabilityQuality = Scalability::GetQualityLevels();
		Settings().ScalabilityQuality.ResolutionQuality =
			Percent > 0 ? FMath::Clamp(Percent, LeastRenderScale, 100.0f) : 0;
		Apply();
	}

	float FieldOfView()
	{
		float Degrees = DefaultFieldOfView;
		GConfig->GetFloat(DisplaySection, FieldKey, Degrees, GGameUserSettingsIni);
		return FMath::Clamp(Degrees, LeastFieldOfView, MostFieldOfView);
	}

	void SetFieldOfView(float Degrees)
	{
		GConfig->SetFloat(DisplaySection, FieldKey, FMath::Clamp(Degrees, LeastFieldOfView, MostFieldOfView),
			GGameUserSettingsIni);
	}

	bool FullScreen()
	{
		// What the game runs as, which the command line may have set.
		const EWindowMode::Type Mode =
			GEngine && GEngine->GameViewport ? GSystemResolution.WindowMode : Settings().GetFullscreenMode();
		return Mode != EWindowMode::Windowed;
	}

	void SetFullScreen(bool bFull)
	{
		UGameUserSettings& User = Settings();
		User.SetFullscreenMode(bFull ? EWindowMode::WindowedFullscreen : EWindowMode::Windowed);
		User.SetScreenResolution(bFull ? User.GetDesktopResolution() : WindowSize);
		if (GEngine->GameViewport)
		{
			User.ApplyResolutionSettings(false);
		}
	}

	bool VSync()
	{
		return Settings().IsVSyncEnabled();
	}

	void SetVSync(bool bOn)
	{
		Settings().ScalabilityQuality = Scalability::GetQualityLevels();
		Settings().SetVSyncEnabled(bOn);
		Apply();
	}

	void DefaultDisplay()
	{
		SetQuality(Epic);
		SetRenderScale(0);
		SetFieldOfView(DefaultFieldOfView);
		SetFullScreen(true);
		SetVSync(false);
	}

	void SaveDisplay()
	{
		Settings().ScalabilityQuality = Scalability::GetQualityLevels();
		Settings().SaveSettings();
		GConfig->Flush(false, GGameUserSettingsIni);
	}

	FString FrameText(double Seconds)
	{
		const double Least = FMath::Max(Seconds, 0.0001);
		return FString::Printf(TEXT("%d ms, %d frames a second"), FMath::RoundToInt32(Least * 1000),
			FMath::RoundToInt32(1 / Least));
	}
}
