// SPDX-License-Identifier: MIT

#include "ArchVizLoading.h"

namespace ArchViz
{
	namespace
	{
		/** Where the line stands when each part of a load begins (mockup 30). */
		constexpr float ReadingAt = 0.05f;
		constexpr float ModelsTo = 0.45f;
		constexpr float BuildingTo = 0.95f;

		/** Over `Total` the line goes from `From` to `To`. */
		float Along(float From, float To, const FLoadProgress& Progress)
		{
			return Progress.Total > 0 ? From + (To - From) * Progress.Done / Progress.Total : From;
		}
	}

	FString StepText(const FScreen& Screen)
	{
		switch (Screen.State)
		{
		case EScreen::Starting:
			return TEXT("Starting");
		case EScreen::Settling:
			return TEXT("Settling the light");
		case EScreen::Loading:
			switch (Screen.Progress.Step)
			{
			case ELoadStep::Models:
				return TEXT("Loading models");
			case ELoadStep::Building:
				return TEXT("Building the scene");
			default:
				return TEXT("Reading the scene");
			}
		default:
			return FString();
		}
	}

	FString CountText(const FScreen& Screen)
	{
		const FLoadProgress& Progress = Screen.Progress;
		if (Screen.State != EScreen::Loading || Progress.Step == ELoadStep::Reading || Progress.Total <= 0)
		{
			return FString();
		}
		return FString::Printf(TEXT("%d of %d"), Progress.Done, Progress.Total);
	}

	float LineFraction(const FScreen& Screen)
	{
		if (Screen.State == EScreen::Settling)
		{
			return 1;
		}
		if (Screen.State != EScreen::Loading)
		{
			return 0;
		}
		switch (Screen.Progress.Step)
		{
		case ELoadStep::Models:
			return Along(ReadingAt, ModelsTo, Screen.Progress);
		case ELoadStep::Building:
			// Without models the building takes their share too.
			return Along(Screen.bModels ? ModelsTo : ReadingAt, BuildingTo, Screen.Progress);
		default:
			return ReadingAt;
		}
	}

	void FSteadiness::Add(double Time, double Luminance, double Exposure)
	{
		if (!(Luminance > 0) || !(Exposure > 0))
		{
			Samples.Reset();
			Since = -1;
			return;
		}
		if (Since < 0)
		{
			Since = Time;
		}
		Samples.Add({ Time, Luminance, Exposure });
		int32 Old = 0;
		while (Old < Samples.Num() && Samples[Old].Time < Time - Window)
		{
			++Old;
		}
		Samples.RemoveAt(0, Old);
	}

	bool FSteadiness::Steady() const
	{
		if (Since < 0 || Samples.IsEmpty() || Samples.Last().Time - Since < Window)
		{
			return false;
		}
		FSample Low = Samples[0], High = Samples[0];
		for (const FSample& Sample : Samples)
		{
			Low.Luminance = FMath::Min(Low.Luminance, Sample.Luminance);
			High.Luminance = FMath::Max(High.Luminance, Sample.Luminance);
			Low.Exposure = FMath::Min(Low.Exposure, Sample.Exposure);
			High.Exposure = FMath::Max(High.Exposure, Sample.Exposure);
		}
		return High.Luminance - Low.Luminance <= Tolerance * High.Luminance &&
			High.Exposure - Low.Exposure <= Tolerance * High.Exposure;
	}
}
