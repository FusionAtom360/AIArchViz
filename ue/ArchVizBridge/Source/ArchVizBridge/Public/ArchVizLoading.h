// SPDX-License-Identifier: MIT
// What the screen before walking says (T-605, mockups 28 to 30): the states of
// the loading statechart in docs/mockups/ue-overlay-flow.md, the parts of a
// load, and when the light counts as steady.

#pragma once

#include "CoreMinimal.h"

namespace ArchViz
{
	/** A state of the loading statechart. `Starting` is Unreal's own startup. */
	enum class EScreen : uint8
	{
		Starting,
		NoPackage,
		Loading,
		Failed,
		Settling,
		Walking,
	};

	/** The parts of a load, in the loader's order. */
	enum class ELoadStep : uint8
	{
		Reading,
		Models,
		Building,
	};

	/** The part a load is in, and how many of its files or elements are done. */
	struct FLoadProgress
	{
		ELoadStep Step = ELoadStep::Reading;
		int32 Done = 0;
		/** Zero while there is nothing to count. */
		int32 Total = 0;
	};

	/** What the screen shows. */
	struct FScreen
	{
		EScreen State = EScreen::Walking;
		FLoadProgress Progress;
		/** Whether this load has had models to load. */
		bool bModels = false;
		/** `project.name` of scene.json, or the folder's name. */
		FString Name;
		/** Why the load failed, in the loader's words, and the folder. */
		FString Error;
		FString Folder;
	};

	/** "Reading the scene", "Loading models" and the like; empty for a state without a line. */
	ARCHVIZBRIDGE_API FString StepText(const FScreen& Screen);

	/** "2 of 5" for a part with something to count; else empty. */
	ARCHVIZBRIDGE_API FString CountText(const FScreen& Screen);

	/** How much of the thin line is filled, 0 to 1. */
	ARCHVIZBRIDGE_API float LineFraction(const FScreen& Screen);

	/**
	 * Whether the picture's light has stopped changing: the exposure and the
	 * average luminance of the frames of the last `Window` seconds stayed
	 * within `Tolerance` of each other. A frame without a reading (zero) starts
	 * over.
	 */
	class ARCHVIZBRIDGE_API FSteadiness
	{
	public:
		static constexpr double Window = 1.0;
		static constexpr double Tolerance = 0.02;

		void Add(double Time, double Luminance, double Exposure);
		bool Steady() const;

	private:
		struct FSample
		{
			double Time;
			double Luminance;
			double Exposure;
		};
		TArray<FSample> Samples;
		double Since = -1;
	};
}
