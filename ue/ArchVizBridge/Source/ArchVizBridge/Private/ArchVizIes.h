// SPDX-License-Identifier: MIT
// IES light profiles (IESNA LM-63) made into textures at run time (T-643,
// spec 12.4). The reader takes what the importer takes: TILT=NONE and Type C
// photometry.

#pragma once

#include "CoreMinimal.h"

class UTextureLightProfile;

namespace ArchViz
{
	/** A profile's angles in degrees and its candela values. */
	struct FIesTable
	{
		TArray<double> Vertical;
		TArray<double> Horizontal;
		/** For each horizontal angle all vertical ones, the multiplier applied. */
		TArray<double> Candela;
		double Peak = 0;

		/**
		 * The candela at a vertical angle of 0 (the light's axis) to 180 and
		 * a horizontal angle of 0 to 360: the file's symmetry applied, and
		 * nothing outside its vertical angles.
		 */
		double At(double VerticalDeg, double HorizontalDeg) const;
	};

	/** Reads an IES file; false with `Error` when it is not one that can be applied. */
	bool ReadIes(TConstArrayView<uint8> Bytes, FIesTable& Out, FString& Error);

	/**
	 * The file as a light profile texture; null with `Why`. Its texture
	 * multiplier makes a light give off its own lumens in total, so the
	 * profile says only where they go.
	 */
	UTextureLightProfile* MakeIesTexture(TConstArrayView<uint8> Bytes, FString& Why);
}
